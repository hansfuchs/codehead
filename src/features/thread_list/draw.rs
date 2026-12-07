use super::{
    Act, Clear, Focus, Frame, Line, Mode, Modifier, Paragraph, ProjTab, Rect, RepoTab, Span, StatusTab, Style,
    ThreadList, View, theme,
};

impl ThreadList {
    /// Filter, repo tabs, view tabs, the list (the host's views: `list`, the host draws them).
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, tick: usize) {
        draw_thread_list(self, frame, area, tick);
    }
}

fn draw_mode_switch(frame: &mut Frame<'_>, filter_row: Rect, input: Rect, thread_list: &mut ThreadList) {
    frame.render_widget(
        Paragraph::new(Span::styled("› ", theme::accent())),
        Rect { width: 2, ..filter_row },
    );
    thread_list.filter.render(frame, input, true);
}

fn draw_mode_manage(frame: &mut Frame<'_>, filter_row: Rect, count_width: u16, thread_list: &mut ThreadList) {
    let label = Style::default().fg(if thread_list.filtering {
        theme::pal().accent
    } else {
        theme::pal().subtext0
    });

    frame.render_widget(Paragraph::new(Span::styled("filter › ", label)), filter_row);
    let input = Rect {
        x: filter_row.x + 9,
        width: filter_row.width.saturating_sub(9 + count_width),
        ..filter_row
    };

    if thread_list.filtering || !thread_list.filter.text().is_empty() {
        thread_list.filter.render(frame, input, thread_list.filtering);
    } else {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "ctrl+f: fuzzy search thread names",
                theme::fg(theme::pal().overlay0),
            )),
            input,
        );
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

fn draw_thread_list(state: &mut ThreadList, frame: &mut Frame, area: Rect, tick: usize) {
    state.poll(true);
    state.hit_regions.rows.clear();
    state.hit_regions.act_rows.clear();

    if area.height < 6 {
        return;
    }

    let row = |i: u16| Rect {
        y: area.y + i,
        height: 1,
        ..area
    };

    draw_filter_header(state, frame, row(0));

    draw_tab_rows(state, frame, row);

    // status tabs (active) / the archived note: a fixed row, out of the list's scroll
    let status_row = row(4);

    if state.has_stats() {
        draw_status_tabs(frame, status_row, state);
    } else if state.view == View::Archived {
        let count = state.visible().len();

        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("archived · {count} · worktrees + branches gone, unarchive brings them back"),
                theme::muted().add_modifier(Modifier::BOLD),
            )),
            status_row,
        );
    }

    let mut list = Rect {
        y: area.y + 5,
        height: area.height.saturating_sub(5),
        ..area
    };

    // the question / the status: the last rows (a long one wraps)
    let foot_line = footer_line(state);

    let foot_h = foot_line.as_ref().map_or(0, |line| foot_height(line, list));

    let foot = Rect {
        y: list.bottom().saturating_sub(foot_h),
        height: foot_h,
        ..list
    };

    if foot_line.is_some() {
        list.height = list.height.saturating_sub(foot_h + 1);
    }

    state.list = list;

    if state.view.cards() {
        state.draw_cards(frame, list, tick);
    }

    if let Some(line) = foot_line {
        frame.render_widget(Clear, foot);
        frame.render_widget(Paragraph::new(line).wrap(ratatui::widgets::Wrap { trim: false }), foot);
    }

    state.draw_actions(frame, list);

    if let Some(form) = state.form.as_mut() {
        form.draw(frame, area);

        if let Some(panel) = form.access_panel.as_mut() {
            panel.draw(frame, area);
        }
    }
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

fn draw_filter_header(state: &mut ThreadList, frame: &mut Frame, filter_row: Rect) {
    // the filter
    let total = state
        .cards
        .iter()
        .filter(|card| card.archived() == (state.view == View::Archived))
        .count();
    let shown = state.visible().len();

    let count_label = if state.view.cards() && shown != total {
        format!("{shown} of {total} ")
    } else {
        String::new()
    };

    let count_width = unicode_width::UnicodeWidthStr::width(count_label.as_str()) as u16;
    let input = Rect {
        x: filter_row.x + 2,
        width: filter_row.width.saturating_sub(2 + count_width),
        ..filter_row
    };

    match state.mode {
        Mode::Switch => {
            draw_mode_switch(frame, filter_row, input, state);
        }
        Mode::Manage => {
            draw_mode_manage(frame, filter_row, count_width, state);
        }
    }

    if count_width > 0 {
        frame.render_widget(
            Paragraph::new(Line::styled(count_label, theme::fg(theme::pal().subtext0)).right_aligned()),
            filter_row,
        );
    }
}

fn draw_tab_rows(state: &mut ThreadList, frame: &mut Frame, row: impl Fn(u16) -> Rect) {
    // repo tabs, view tabs
    let tabs = state.repo_tabs();
    let cur = state.repo_tab();

    state.repos.i = tabs.iter().position(|tab| *tab == cur).unwrap_or(0);
    let labels: Vec<String> = tabs.iter().map(RepoTab::label).collect();

    state
        .repos
        .draw(frame, row(1), "repo   ", &labels, state.focus == Focus::Repos);
    let ptabs = state.proj_tabs();
    let pcur = state.proj_tab();

    state.projs.i = ptabs.iter().position(|tab| *tab == pcur).unwrap_or(0);
    let labels: Vec<String> = ptabs.iter().map(ProjTab::label).collect();

    state
        .projs
        .draw(frame, row(2), "project", &labels, state.focus == Focus::Projects);
    let all = state.views_all();

    state.views.i = all.iter().position(|view| *view == state.view).unwrap_or(0);
    let labels: Vec<String> = all.iter().map(|view| state.view_label(*view)).collect();

    state
        .views
        .draw(frame, row(3), "show   ", &labels, state.focus == Focus::Views);
}

fn footer_line(state: &ThreadList) -> Option<Line<'static>> {
    if let Some(pending) = state
        .job_state
        .pending
        .as_ref()
        .filter(|pending| !pending.held.is_empty())
    {
        return Some(held_question(state, &pending.held));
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
            [] => format!(" archive {count} thread(s)? "),
            [one] if count == 1 => format!(" {one}: archive anyway? "),
            _ => format!(" archive {count} thread(s), {} open (work not landed)? ", open.len()),
        };

        let (ask, why) = match pending.act {
            Act::Archive => (
                ask_archive,
                "hosts stop, worktrees + branches go (uncommitted files → git stash), unarchive brings them back",
            ),
            _ => (
                format!(" delete {count} thread(s) + worktree(s)? "),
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

/// The 2nd question of an archive: HELD threads (id, risks) hold work it deletes or leaves
/// unmerged. Per thread: its title, its risks.
fn held_question(state: &ThreadList, held: &[(String, Vec<String>)]) -> Line<'static> {
    let ask = format!(" {} thread(s) hold work at risk: archive anyway? ", held.len());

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
