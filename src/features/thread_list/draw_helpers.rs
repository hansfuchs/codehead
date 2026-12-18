use super::chains::{GUTTER, Place};
use super::{
    Act, Block, BorderType, Borders, CardsAt, Clear, Focus, Frame, Line, Mode, Modifier, Paragraph, Rect, RepoTab,
    Span, StatusTab, Style, ThreadList, View, theme, thread_card,
};
use crate::domain::notifications::{Kind, Note};
use ratatui::buffer::Buffer;

impl ThreadList {
    /// The cards in LIST; returns the width of the count of hidden cards (0: none).
    pub(super) fn draw_cards(&mut self, frame: &mut Frame, list: Rect, tick: usize) -> u16 {
        let cards = if self.cards_at == super::CardsAt::Flush {
            flush(list)
        } else {
            padded(list)
        };

        // the count of hidden cards: on the last tab row, right above LIST
        draw_cards_thread_list(self, frame, cards, list.y.saturating_sub(1), tick)
    }

    fn draw_card(
        frame: &mut Frame<'_>,
        list: Rect,
        context: &mut CardRow<'_, '_, '_, '_>,
        vis: &[usize],
        card_height: impl Fn(usize) -> u16,
        ys: &[u16],
        tags: &[Span<'static>],
    ) {
        let (pos, offset, place) = (context.pos, context.offset, context.place);

        // the card drawn whole off screen; its rows inside the list copied in (a card at the
        // list's top / bottom edge shows in part, 0 gap)
        let full = Rect {
            y: 0,
            height: card_height(pos),
            ..list
        };
        let mut rect = Rect {
            height: thread_card::card_h(!tags.is_empty()),
            ..full
        };

        if matches!(place, Place::Member { .. }) {
            rect.x += GUTTER;
            rect.width = rect.width.saturating_sub(GUTTER);
        }

        let card = &context.cards[vis[pos]];
        let mut buf = Buffer::empty(full);
        let first_row = offset.saturating_sub(ys[pos]);
        let end_row = (offset + list.height).saturating_sub(ys[pos]).min(full.height);
        let screen_y = list.y + ys[pos] + first_row - offset;

        copy_card_rows(&mut buf, frame.buffer_mut(), first_row..end_row, screen_y, true);

        thread_card::draw_card(
            &mut buf,
            rect,
            card,
            thread_card::Look {
                cursor: context.cursor_from(pos),
                here: context.here == Some(card.id.as_str()),
                age: true,
                tags,
                inset: if context.flush { 1 } else { 2 },
                mark: (context.mode == Mode::Manage || !context.selected.is_empty())
                    .then(|| context.selected.contains(&card.id)),
            },
            context.tick,
        );

        super::chains::draw_place(&mut buf, rect, place, !tags.is_empty());

        draw_heading(&mut buf, rect, context);
        copy_card_rows(&mut buf, frame.buffer_mut(), first_row..end_row, screen_y, false);
        context.rows.push((
            Rect {
                y: screen_y,
                height: end_row - first_row,
                ..rect
            },
            pos,
        ));
    }

    /// The least scroll that shows ROWS (the cursor's card) in a list of HEIGHT, 0 gap at the end
    /// of the TOTAL rows.
    fn keep_in_view(&mut self, rows: std::ops::Range<u16>, total: u16, height: u16) {
        if rows.start < self.offset {
            self.offset = rows.start;
        } else if rows.end > self.offset + height {
            self.offset = rows.end.saturating_sub(height);
        }

        self.offset = self.offset.min(total.saturating_sub(height));
    }

    /// What lies over the list: the actions dropdown at the cursor's card, the edit form in AREA.
    pub(crate) fn draw_over(&mut self, frame: &mut Frame, area: Rect) {
        draw_actions_thread_list(self, frame, self.list);

        let Some(form) = self.form.as_mut() else { return };

        form.draw(frame, area);

        if let Some(panel) = form.access_panel.as_mut() {
            panel.draw(frame, area);
        }
    }
}

/// The heading of the group that starts with this card, on the card's empty top row.
fn draw_heading(buf: &mut Buffer, rect: Rect, context: &CardRow<'_, '_, '_, '_>) {
    let Some(heading) = context.heading else { return };
    let inset = if context.flush { 1 } else { 2 };

    buf.set_line(
        rect.x + inset,
        0,
        &Line::from(heading.spans()),
        rect.width.saturating_sub(inset),
    );
}

/// Rows ROWS of the off-screen CARD and the SCREEN rows from `SCREEN_Y` on: `INTO_CARD` the
/// screen's cells into the card (what lies under it), else the card onto the screen.
fn copy_card_rows(card: &mut Buffer, screen: &mut Buffer, rows: std::ops::Range<u16>, screen_y: u16, into_card: bool) {
    let area = card.area;
    let cells = rows
        .clone()
        .flat_map(|row| (area.x..area.right()).map(move |x| (x, row)));

    for (x, row) in cells {
        let y = screen_y + row - rows.start;

        if into_card {
            card[(x, row)] = screen[(x, y)].clone();
        } else {
            screen[(x, y)] = card[(x, row)].clone();
        }
    }
}

fn draw_actions_list(
    frame: &mut Frame<'_>,
    cur: usize,
    acts: &[Act],
    area: Rect,
    title: String,
    thread_list: &mut ThreadList,
) {
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(title, theme::accent_bold()))
        .style(theme::text());
    let inner = block.inner(area);

    frame.render_widget(block, area);

    for (i, act) in acts.iter().enumerate() {
        let row = Rect {
            y: inner.y + i as u16,
            height: 1,
            ..inner
        };
        if row.y >= inner.bottom() {
            break;
        }

        let highlighted = i == cur.min(acts.len() - 1);
        let style = if highlighted { theme::pill() } else { Style::default() };
        let line = Line::from(vec![
            Span::styled(
                format!(" {:<6}", act.key()),
                if highlighted {
                    style.add_modifier(Modifier::BOLD)
                } else {
                    theme::accent()
                },
            ),
            Span::styled(act.label().to_string(), if highlighted { style } else { theme::text() }),
        ]);

        frame.render_widget(Paragraph::new(line).style(style), row);
        thread_list.hit_regions.act_rows.push((row, *act));
    }
}

pub(super) fn draw_cards_msg(frame: &mut Frame<'_>, list: Rect, thread_list: &mut ThreadList) {
    let msg = if thread_list.card_reads.loading.is_some() && thread_list.cards.is_empty() {
        "reading threads…".to_string()
    } else if !thread_list.filter.text().trim().is_empty() {
        "0 matches".into()
    } else if thread_list.view == View::Archived {
        "0 archived threads".into()
    } else if thread_list.stat_tab() != StatusTab::All {
        format!("0 {} threads", thread_list.stat_tab().label())
    } else if thread_list.repo_tab() != RepoTab::All {
        "0 threads in this repo".into()
    } else {
        "0 threads".into()
    };

    frame.render_widget(
        Paragraph::new(Span::styled(msg, theme::muted())),
        Rect {
            x: list.x + 1,
            width: list.width.saturating_sub(1),
            height: 1,
            ..list
        },
    );
}

/// Virtual y of each of COUNT cards (`card_height` per position), and the height of them all.
fn card_tops(count: usize, card_height: impl Fn(usize) -> u16) -> (Vec<u16>, u16) {
    let mut ys = Vec::with_capacity(count);
    let mut y = 0u16;

    for pos in 0..count {
        ys.push(y);
        y += card_height(pos);
    }

    (ys, y)
}

/// The tags of CARD (own line below its status line): its top note, how it came into its chain.
fn card_tags(card: &thread_card::Card, place: Place, notes: &[Note]) -> Vec<Span<'static>> {
    // a shipped thread: its status line says so, 0 step waits on work that is in the base. A step
    // to review: the status line says so, 0 tag repeats it
    let hidden = |kind: Kind| match kind {
        Kind::Step => card.shipped() || card.completion.review,
        // marked open: the owner said its work is not in the base
        Kind::Merged => card.shipped() || card.mark.is_some(),
        _ => false,
    };
    let mine: Vec<&Note> = notes
        .iter()
        .filter(|note| note.thread == card.id && !hidden(note.kind))
        .collect();
    let mut tags: Vec<Span<'static>> = crate::ui::notification_badge::card_tag(&mine).into_iter().collect();

    if let Some(came) = super::chains::came_tag(place) {
        let gap = if tags.is_empty() { "" } else { " · " };

        tags.push(Span::styled(format!("{gap}{came}"), theme::muted()));
    }

    tags
}

struct CardRow<'cards, 'here, 'selected, 'rows> {
    tick: usize,
    focused: bool,
    pos: usize,
    cards: &'cards [crate::ui::thread_card::Card],
    offset: u16,
    cursor: usize,
    here: Option<&'here str>,
    mode: Mode,
    flush: bool,
    selected: &'selected std::collections::HashSet<String>,
    rows: &'rows mut Vec<(Rect, usize)>,
    place: Place,
    heading: Option<super::groups::Heading>,
}

impl CardRow<'_, '_, '_, '_> {
    /// The cursor as the row at POS sees it.
    fn cursor_from(&self, pos: usize) -> thread_card::Cursor {
        match (self.focused, pos == self.cursor) {
            (true, true) => thread_card::Cursor::On,
            (true, false) => thread_card::Cursor::Elsewhere,
            (false, _) => thread_card::Cursor::Off,
        }
    }
}

/// OUTER short of 1 row at its top and its bottom: a scrolled row never touches the tabs above
/// or what lies below.
/// OUTER for flush cards: 0 empty row on top, 1 column more on the left (the highlight's pad
/// left of the text).
fn flush(outer: Rect) -> Rect {
    let bleed = u16::from(outer.x > 0);

    Rect {
        x: outer.x - bleed,
        width: outer.width + bleed,
        ..outer
    }
}

fn padded(outer: Rect) -> Rect {
    Rect {
        y: outer.y + 1,
        height: outer.height.saturating_sub(2),
        ..outer
    }
}

fn draw_cards_thread_list(state: &mut ThreadList, frame: &mut Frame, list: Rect, count_y: u16, tick: usize) -> u16 {
    let places = state.rows();
    let vis: Vec<usize> = places.iter().map(|(i, _)| *i).collect();

    if vis.is_empty() {
        draw_cards_msg(frame, list, state);
        return 0;
    }

    state.cursor = state.cursor.min(vis.len() - 1);
    let cards = &state.cards;
    let notes = crate::domain::notifications::unseen(state.here.as_deref());
    let tags: Vec<Vec<Span<'static>>> = places
        .iter()
        .map(|(i, place)| card_tags(&cards[*i], *place, &notes))
        .collect();

    let headings = state.headings(&places);

    // a group's last card: 1 empty row more, the heading of the next group stands free
    let card_height = |pos: usize| {
        let ends = headings.get(pos + 1).is_some_and(Option::is_some);

        thread_card::card_h(!tags[pos].is_empty()) + u16::from(ends)
    };

    let (ys, total) = card_tops(vis.len(), card_height);
    let top = ys[state.cursor];
    let bottom = top + card_height(state.cursor);

    state.keep_in_view(top..bottom, total, list.height);
    let focused = state.focus == Focus::List && state.keys == super::Keys::Held;
    let shows = |pos: usize| ys[pos] < state.offset + list.height && ys[pos] + card_height(pos) > state.offset;

    for pos in (0..vis.len()).filter(|&pos| shows(pos)) {
        ThreadList::draw_card(
            frame,
            list,
            &mut CardRow {
                tick,
                focused,
                pos,
                cards: &state.cards,
                offset: state.offset,
                cursor: state.cursor,
                here: state.here.as_deref(),
                mode: state.mode,
                flush: state.cards_at == super::CardsAt::Flush,
                selected: &state.sel,
                rows: &mut state.hit_regions.rows,
                place: places[pos].1,
                heading: headings[pos],
            },
            &vis,
            card_height,
            &ys,
            &tags[pos],
        );
    }

    state.card_reads.fx.apply(frame, list, state.card_reads.version);
    let (above, below) = hidden_counts(&ys, card_height, state.offset, list.height);
    let count_row = Rect {
        y: count_y,
        height: 1,
        ..list
    };

    draw_overflow(frame, count_row, above, below)
}

/// The cards above OFFSET and below OFFSET + HEIGHT (in part counts), of the cards at YS.
fn hidden_counts(ys: &[u16], card_height: impl Fn(usize) -> u16, offset: u16, height: u16) -> (usize, usize) {
    let above = ys.iter().filter(|&&y| y < offset).count();
    let below = (0..ys.len())
        .filter(|&pos| ys[pos] + card_height(pos) > offset + height)
        .count();

    (above, below)
}

fn draw_actions_thread_list(state: &mut ThreadList, frame: &mut Frame, list: Rect) {
    let Some(cur) = state.job_state.actions else { return };
    let acts = state.acts();

    if acts.is_empty() {
        state.job_state.actions = None;
        return;
    }

    let card = state
        .hit_regions
        .rows
        .iter()
        .find(|(_, pos)| *pos == state.cursor)
        .map(|(rect, _)| rect.y);

    // the chat view's sidebar is narrow: the dropdown goes right of it, beside the card
    let beside = state.cards_at == CardsAt::Flush;
    let screen = frame.area();

    let bounds = if beside {
        Rect::new(
            list.right() + 1,
            screen.y,
            screen.right().saturating_sub(list.right() + 1),
            screen.height,
        )
    } else {
        list
    };

    let anchor = card.map_or(list.y, |y| if beside { y } else { y + 2 });
    let width = acts
        .iter()
        .map(|act| act.label().chars().count() as u16 + 10)
        .max()
        .unwrap_or(20)
        .min(bounds.width);
    let height = acts.len() as u16 + 2;
    let y = anchor.min(bounds.bottom().saturating_sub(height)).max(bounds.y);
    let area = Rect {
        x: if beside {
            bounds.x
        } else {
            list.right().saturating_sub(width + 1)
        },
        y,
        width,
        height: height.min(bounds.height),
    };

    frame.render_widget(Clear, area);
    let count = state.targets().len();

    let title = if count > 1 {
        format!(" {count} threads ")
    } else {
        " actions ".into()
    };

    draw_actions_list(frame, cur, &acts, area, title, state);
}

/// `3↑ · 5↓` right-aligned in ROW.
/// The count of hidden cards, right on ROW; returns its width (0: 0 hidden).
fn draw_overflow(frame: &mut Frame, row: Rect, above: usize, below: usize) -> u16 {
    if above + below == 0 {
        return 0;
    }

    let text = format!("{above}↑ · {below}↓");
    let width = text.chars().count() as u16;

    frame.render_widget(Paragraph::new(Span::styled(text, theme::muted())).right_aligned(), row);

    width
}

#[cfg(test)]
#[path = "thread_list_rows_tests.rs"]
mod tests;
