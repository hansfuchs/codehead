use super::prefix::{Checkpoint, State};
use super::{
    Color, Colors, Drawn, Fold, HashMap, Item, Level, Line, Modifier, Open, Picker, Row, Run, Span, Style, Thread,
    Wave, ask_rows, ask_title, box_style, clock, color_of, draw_note, fill_bg, guard_rows, head_row, kid_rows, kid_tag,
    memo, name_row, owner_bubble, sections, shell_rows, theme,
};
use crate::domain::chat::Ask;
use crate::ui::padding;

mod messages;

/// Columns of an agent's box at most: lines past it are hard to read on a wide screen.
pub(super) const AGENT_WIDTH: usize = 120;

/// The thread as boxes: what every item needs, the rows so far, the open box.
struct Bubbles<'render> {
    thread: &'render Thread,
    colors: &'render Colors,
    roster: &'render [(String, String)],
    fold: &'render Fold<'render>,
    /// The stream's columns (the owner's bubbles).
    full: usize,
    /// An agent's box: max. `AGENT_WIDTH`.
    width: usize,
    /// Its content, right of its 2 columns of padding.
    inner: usize,
    /// The last item of each agent at work: its box gets the wave.
    last_of: HashMap<&'render str, usize>,
    drawn: Drawn,
    cur: Option<Open>,
}

pub(super) fn draw_bubbles(
    thread: &Thread,
    width: u16,
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
    (checkpoint, start): (Checkpoint, Option<(Drawn, State, usize)>),
) -> Drawn {
    // the owner's bubbles: right-aligned in the whole stream; the agents' boxes: max. AGENT_WIDTH
    let full = usize::from(width.max(12));
    let width = full.min(AGENT_WIDTH);

    // the earlier turns' rows of the last frame (`prefix`), else from the 1st item
    let (drawn, cur, from) = match start {
        Some((drawn, State::Bubbles(cur), from)) => (drawn, cur, from),
        _ => (Drawn::default(), None, 0),
    };

    if from == 0 {
        memo::warm_markdown(bubble_jobs(thread, colors, (full, width)));
    }

    let mut bubbles = Bubbles {
        thread,
        colors,
        roster,
        fold,
        full,
        width,
        inner: width - 2,
        last_of: last_working_items(thread),
        drawn,
        cur,
    };

    for (idx, item) in thread.items.iter().enumerate().skip(from) {
        checkpoint.mark(idx, &mut bubbles.drawn, || State::Bubbles(bubbles.cur.clone()));
        bubbles.item(idx, item);
    }

    bubbles.close();

    // agents at work with 0 output in this turn yet have 0 box: their header card shows the work
    if let Some(open_ask) = thread.asks.first() {
        bubbles.ask(open_ask, ask);
    }

    bubbles.drawn
}

impl<'render> Bubbles<'render> {
    fn item(&mut self, idx: usize, item: &Item) {
        let silent = sections::draws_nothing(self.thread, self.fold, idx, item);

        // an item outside the open box: the box closes first (its bottom border: its last item's)
        if !silent && !joins(self.cur.as_ref(), item) {
            self.close();
        }

        self.drawn.starts.push(self.drawn.rows.len());

        if silent {
            return;
        }

        match item {
            Item::Prompt { from, to, text, ts } if from == "owner" => {
                self.gap();
                owner_bubble(&mut self.drawn, self.full, text, &to_note(to), *ts);
            }
            // the owner's alone is in this form
            Item::Prompt { .. } => {}
            Item::Settled { .. } => self.settled(item),
            Item::Message(message) => {
                self.gap_unless(sections::follows_message(self.thread, idx));
                let site = self.site(idx, Span::raw("  "));

                sections::draw_message(&site, &mut self.drawn, message, color_of(self.colors, &message.from));
            }
            Item::Text { agent, ts, .. } | Item::Run(Run { agent, start: ts, .. }) | Item::Sub { agent, ts, .. } => {
                self.agent_item(idx, item, agent, *ts);
            }
            Item::Kid { .. } => self.kid(item),
            Item::Shell {
                command,
                output,
                code,
                ts,
                dir,
            } => self.plain(shell_rows(command, output, *code, *ts, dir.as_deref(), self.width)),
            Item::Note(note) if note.level == Level::Gone => {}
            Item::Note(note) => draw_note(&mut self.drawn, note, self.fold, self.width),
            Item::Guard { agent, refs, later } => self.plain(guard_rows(agent, refs, later, self.width)),
            Item::House(house) => {
                sections::draw_house(&self.site(idx, Span::raw("  ")), &mut self.drawn, house);
            }
        }
    }

    /// 1 blank row, 0 on top of the stream.
    fn gap(&mut self) {
        self.gap_unless(self.drawn.rows.is_empty());
    }

    fn gap_unless(&mut self, joined: bool) {
        if !joined && !self.drawn.rows.is_empty() {
            self.drawn.rows.push(Row::plain(Line::raw("")));
        }
    }

    /// ROWS in 0 box.
    fn plain(&mut self, rows: Vec<Row>) {
        self.gap();
        self.drawn.rows.extend(rows);
    }

    /// Where item IDX draws, BAR in front of every row.
    fn site(&self, idx: usize, bar: Span<'static>) -> sections::Site<'render> {
        sections::Site {
            thread: self.thread,
            fold: self.fold,
            item: idx,
            width: self.inner,
            margin: vec![bar],
        }
    }

    /// A new box, TOP its 1st row, NAME in its bottom border.
    fn open(&mut self, border: Style, top: Row, name: Vec<Span<'static>>) {
        self.gap();
        self.cur = Some(Open {
            start: self.drawn.rows.len(),
            border,
            agent: None,
            minute: String::new(),
            name,
            wave: None,
        });
        self.drawn.rows.push(top);
    }

    fn close(&mut self) {
        let Some(open) = self.cur.take() else { return };

        // 1 blank row above the name row and 1 below it (0 below the 1st row)
        self.drawn.rows.push(Row::plain(Line::raw("")));

        for row in &mut self.drawn.rows[open.start..] {
            close_row(self.width, open.border, row);
        }

        if open.name.is_empty() {
            return;
        }

        let room = open.wave.map_or(0, |_| super::progress::room(self.width));
        let (mut bottom, wave_at) = name_row(self.width, open.border, open.name, usize::from(room));

        fill_bg(&mut bottom, open.border.bg, 0);

        let border = open.border;

        if let (Some(color), Some(agent)) = (open.wave, open.agent) {
            self.drawn.waves.push(Wave {
                row: self.drawn.rows.len(),
                col: wave_at,
                color,
                agent,
                room,
                border: open.border,
            });
        }

        self.drawn.rows.push(bottom);

        let mut below = Row::plain(Line::raw(""));

        close_row(self.width, border, &mut below);
        self.drawn.rows.push(below);
    }

    /// The end of a subagent's thread: a box of its own (0 merge with the agent's own messages).
    fn kid(&mut self, item: &Item) {
        let Item::Kid {
            agent,
            title,
            state,
            text,
            ts,
        } = item
        else {
            return;
        };

        let color = color_of(self.colors, agent);
        let border = box_style(color);
        let mut name = vec![agent_name(agent, color)];

        name.extend(kid_tag(agent, state));
        self.open(border, head_row(self.width, border, Vec::new(), &clock(*ts)), name);

        let bar = [Span::styled("  ", border)];

        self.drawn.rows.extend(kid_rows(title, state, text, self.inner, &bar));
        self.close();
    }

    fn ask(&mut self, open_ask: &Ask, picker: &Picker) {
        let attention = theme::pal().attention();
        let border = box_style(attention);
        let title = ask_title(
            self.thread,
            color_of(self.colors, &open_ask.agent),
            theme::fg(attention),
        );

        self.open(border, head_row(self.width, border, title, ""), Vec::new());
        ask_rows(
            &mut self.drawn,
            open_ask,
            self.inner,
            &[Span::styled("  ", border)],
            picker,
        );
        self.close();
    }
}

fn agent_name(agent: &str, color: Color) -> Span<'static> {
    Span::styled(
        agent.to_owned(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

fn close_row(width: usize, border: Style, row: &mut Row) {
    let row_width = padding::width(&row.line);

    if row_width < width {
        row.line
            .spans
            .push(Span::styled(padding::spaces(width - row_width), border));
    }

    fill_bg(row, border.bg, 0);
}

/// ITEM goes on in the open box CUR: the same agent's text or work.
fn joins(cur: Option<&Open>, item: &Item) -> bool {
    match item {
        Item::Text { agent, .. } | Item::Run(Run { agent, .. }) | Item::Sub { agent, .. } => {
            cur.and_then(|open| open.agent.as_deref()) == Some(agent.as_str())
        }
        _ => false,
    }
}

/// The note in an owner bubble's top border: its recipients when more than 1.
fn to_note(to: &[String]) -> String {
    if to.len() > 1 {
        format!("→ {}", to.join(", "))
    } else {
        String::new()
    }
}

/// The markdown bodies of a full draw (`memo::warm_markdown`), each as its bubble lays it out.
fn bubble_jobs<'text>(thread: &'text Thread, colors: &Colors, (full, width): (usize, usize)) -> Vec<memo::Job<'text>> {
    thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Prompt { from, to, text, ts } if from == "owner" => {
                Some(super::bubbles::owner_job(full, text, &to_note(to), *ts))
            }
            Item::Text { agent, text, .. } if !text.trim().is_empty() => {
                let bar = vec![Span::styled("  ", messages::agent_border(colors, agent))];

                Some((text.as_str(), width - 2, bar))
            }
            _ => None,
        })
        .collect()
}

fn last_working_items(thread: &Thread) -> HashMap<&str, usize> {
    let last_of: HashMap<&str, usize> = thread
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            Item::Text { agent, .. } | Item::Run(Run { agent, .. }) | Item::Sub { agent, .. } => {
                Some((agent.as_str(), i))
            }
            _ => None,
        })
        .collect();
    let turn_at = thread
        .items
        .iter()
        .rposition(|item| matches!(item, Item::Prompt { .. } | Item::Message(_) | Item::Settled { .. }));

    last_of
        .into_iter()
        .filter(|&(_, last)| turn_at.is_none_or(|turn| last > turn))
        .collect()
}
