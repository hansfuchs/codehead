use super::{
    Act, Clear, Focus, Frame, Line, Mode, Modifier, Paragraph, Pending, Rect, RepoTab, Span, StatusTab, ThreadList,
    View, theme,
};
use crate::domain::naming::counted;
use crate::ui::filter_row;

impl ThreadList {
    /// Filter, repo tabs, view tabs, the list (the host's views: `list`, the host draws them).
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, tick: usize) {
        self.poll(true);
        self.hit_regions.rows.clear();
        self.hit_regions.act_rows.clear();

        if area.height < 6 {
            return;
        }

        // the rows below the search box, from 0 on
        let row = |i: u16| Rect {
            y: area.y + filter_row::HEIGHT + i,
            height: 1,
            ..area
        };

        draw_filter_header(
            self,
            frame,
            Rect {
                height: filter_row::HEIGHT,
                ..area
            },
        );

        draw_tab_rows(self, frame, row);
        let mut status = if self.has_repos() { 2 } else { 1 };

        if self.has_spaces() {
            self.draw_space_row(frame, row(status));
            status += 1;
        }

        let mut list = Rect {
            y: row(status + 1).y,
            height: area.height.saturating_sub(filter_row::HEIGHT + status + 1),
            ..area
        };

        // the question / the status: the last rows (a long one wraps)
        self.ask_later();
        let foot_line = footer_line(self);

        let foot_h = foot_line.as_ref().map_or(0, |line| foot_height(line, list));

        let foot = Rect {
            y: list.bottom().saturating_sub(foot_h),
            height: foot_h,
            ..list
        };

        if foot_line.is_some() {
            list.height = list.height.saturating_sub(foot_h + 1);
        }

        self.list = list;

        let count_width = if self.view.cards() {
            self.draw_cards(frame, list, tick)
        } else {
            0
        };

        filter_row::mark(frame.buffer_mut(), list, &self.filter.text());

        // after the cards: the count of hidden cards sits at the row's right end, the tabs left of it
        draw_status_row(self, frame, row(status), count_width);

        if let Some(line) = foot_line {
            frame.render_widget(Clear, foot);
            frame.render_widget(Paragraph::new(line).wrap(ratatui::widgets::Wrap { trim: false }), foot);
        }

        self.draw_over(frame, area);
    }
}

fn draw_status_tabs(frame: &mut Frame<'_>, status_row: Rect, thread_list: &mut ThreadList) {
    let tab = thread_list.stat_tab();

    thread_list.stats.i = StatusTab::ALL.iter().position(|status| *status == tab).unwrap_or(0);
    let counts = thread_list.stat_counts();
    let labels: Vec<String> = StatusTab::ALL
        .iter()
        .zip(counts)
        .map(|(status, count)| format!("{} {count}", status.label()))
        .collect();

    thread_list.stats.draw(
        frame,
        status_row,
        "status ",
        &labels,
        thread_list.focus == Focus::Status,
    );

    if let Some(x) = thread_list.stats.end().filter(|_| !tab.hint().is_empty()) {
        let hint_area = Rect {
            x: x + 1,
            width: status_row.right().saturating_sub(x + 1),
            ..status_row
        };

        frame.render_widget(Paragraph::new(Span::styled(tab.hint(), theme::muted())), hint_area);
    }
}

/// Status tabs or the archived note: a fixed row outside the scroll; `COUNT_WIDTH` columns at its right stay free.
fn draw_status_row(state: &mut ThreadList, frame: &mut Frame, row: Rect, count_width: u16) {
    let reserved = if count_width > 0 { count_width + 1 } else { 0 };
    let status_row = Rect {
        width: row.width.saturating_sub(reserved),
        ..row
    };

    if state.has_stats() {
        draw_status_tabs(frame, status_row, state);
        return;
    }

    if state.view != View::Archived {
        return;
    }

    let note = format!(
        "archived · {} · unarchive brings worktree + branch back",
        state.visible().len()
    );

    frame.render_widget(
        Paragraph::new(Span::styled(
            crate::ui::thread_card::fit(&note, usize::from(status_row.width)),
            theme::muted().add_modifier(Modifier::BOLD),
        )),
        status_row,
    );
}

/// Rows of LINE wrapped in LIST's width: max. half of LIST.
fn foot_height(line: &Line<'_>, list: Rect) -> u16 {
    let plain: String = line.spans.iter().map(|span| span.content.as_ref()).collect();

    (crate::ui::text_wrap::rows(&plain, usize::from(list.width)).len().max(1) as u16).min(list.height / 2)
}

fn status_line(state: &ThreadList) -> Option<Line<'static>> {
    state.job_state.status.as_ref().map(|(text, err, _)| {
        Line::styled(
            format!(" {text}"),
            if *err {
                theme::fg(theme::pal().error())
            } else {
                theme::fg(theme::pal().success())
            },
        )
    })
}

fn draw_filter_header(state: &mut ThreadList, frame: &mut Frame, area: Rect) {
    let total = state
        .cards
        .iter()
        .filter(|card| card.archived() == (state.view == View::Archived))
        .count();
    let shown = state.visible().len();

    let count = if state.view.cards() {
        filter_row::count(&state.filter.text(), shown, total)
    } else {
        String::new()
    };

    // switch: the search has the keys (typing searches); manage: ctrl+f gives them to it
    let (focused, matches) = match state.mode {
        Mode::Switch => (true, "type to search"),
        Mode::Manage => (state.filtering, "name"),
    };

    let look = filter_row::Look {
        place: "threads",
        focused,
        matches,
        count: &count,
        ..Default::default()
    };

    filter_row::draw_input(frame, area, &mut state.filter, &look);
}

fn draw_tab_rows(state: &mut ThreadList, frame: &mut Frame, row: impl Fn(u16) -> Rect) {
    // repo tabs, view tabs
    let tabs = state.repo_tabs();
    let cur = state.repo_tab();

    state.repos.i = tabs.iter().position(|tab| *tab == cur).unwrap_or(0);
    let labels: Vec<String> = tabs.iter().map(RepoTab::label).collect();

    // 1 repo: 0 rows (the draw clears its click areas)
    let repos = u16::from(state.has_repos());
    let repo_row = Rect {
        height: repos,
        ..row(0)
    };

    state
        .repos
        .draw(frame, repo_row, "repo   ", &labels, state.focus == Focus::Repos);
    let all = state.views_all();

    state.views.i = all.iter().position(|view| *view == state.view).unwrap_or(0);
    let labels: Vec<String> = all.iter().map(|view| state.view_label(*view)).collect();

    state
        .views
        .draw(frame, row(repos), "show   ", &labels, state.focus == Focus::Views);
}

fn footer_line(state: &ThreadList) -> Option<Line<'static>> {
    if let Some(pending) = state
        .job_state
        .pending
        .as_ref()
        .filter(|pending| !pending.held.is_empty())
    {
        return Some(held_question(state, pending));
    }

    if let Some(pending) = &state.job_state.pending {
        let count = pending.ids.len();

        // threads with work not in the base: the question names it
        let open: Vec<String> = pending
            .ids
            .iter()
            .filter_map(|id| {
                state
                    .cards
                    .iter()
                    .find(|card| &card.id == id)?
                    .land
                    .clone()
                    .filter(crate::domain::landed::Land::open)
            })
            .map(|land| land.badge())
            .collect();

        let ask_archive = match open.as_slice() {
            [] => format!(" archive {}? ", counted(count, "thread")),
            [one] if count == 1 => format!(" {one}: archive anyway? "),
            _ => format!(
                " archive {}, {} open (work not landed)? ",
                counted(count, "thread"),
                open.len()
            ),
        };

        let (ask, why) = match pending.act {
            Act::Archive => (
                ask_archive,
                "hosts stop, worktrees + branches go (uncommitted files → git stash), unarchive brings them back",
            ),
            _ => (
                format!(" delete {}, worktrees too? ", counted(count, "thread")),
                "uncommitted files → git stash, pushed branches go",
            ),
        };

        Some(Line::from(vec![
            Span::styled(ask, theme::pill().add_modifier(Modifier::BOLD)),
            Span::styled(" enter: yes · esc: no  ", theme::accent()),
            Span::styled(why, theme::muted()),
        ]))
    } else {
        status_line(state)
    }
}

/// The 2nd question of an archive or delete: the held threads hold work it deletes or leaves unmerged.
fn held_question(state: &ThreadList, pending: &Pending) -> Line<'static> {
    let held = &pending.held;

    let verb = if pending.act == Act::Delete {
        "delete"
    } else {
        "archive"
    };

    let ask = format!(" work at risk in {}: {verb} anyway? ", counted(held.len(), "thread"));

    let risks: Vec<String> = held
        .iter()
        .map(|(id, risks)| {
            let title = state
                .cards
                .iter()
                .find(|card| &card.id == id)
                .map_or_else(|| id.clone(), |card| card.title.clone());

            format!("{title}: {}", risks.join(" · "))
        })
        .collect();

    Line::from(vec![
        Span::styled(ask, theme::pill().add_modifier(Modifier::BOLD)),
        Span::styled(" enter: yes · esc: no  ", theme::accent()),
        Span::styled(risks.join(" │ "), theme::muted()),
    ])
}
