use super::{INPUT_ROWS, MIN_HEADER_SCREEN, MIN_INPUT_ROWS, Pane, Rect, View, header_rows, input_width};

pub(super) struct PromptLayout {
    pub(super) area: Rect,
    pub(super) footer: Rect,
    pub(super) hint: Rect,
    pub(super) input: Rect,
    pub(super) bubble: Rect,
    /// The checks pane right of the bubble (0 width: off).
    pub(super) checks: Rect,
    pub(super) header: Rect,
    pub(super) title: Rect,
}

impl PromptLayout {
    pub(super) fn new(view: &View, area: Rect) -> Self {
        let footer = Rect {
            y: area.bottom().saturating_sub(1),
            height: 1,
            ..area
        };
        let hint = Rect {
            y: footer.y.saturating_sub(1),
            ..footer
        };
        let side = super::checks_pane::ChecksPane::width(&view.thread.checks, area);
        let width = input_width(area.width - side).max(1);
        let least = least_rows(view, area);
        let rows = (view.prompt.input.rows_for(width) as u16).clamp(least, INPUT_ROWS);
        let bottom = hint.y.saturating_sub(1);
        let input_top = bottom.saturating_sub(rows);
        let input = Rect {
            x: area.x + 1,
            y: input_top,
            width,
            height: rows,
        };
        let bubble_top = input_top.saturating_sub(1);
        let bubble = Rect {
            y: bubble_top,
            width: area.width - side,
            height: bottom + 1 - bubble_top,
            ..area
        };
        let checks = checks_rect(bubble, side);
        let header_height = Self::header_height(view, area);
        let header = Rect {
            // 1 empty row (the header's last) above the prompt box
            y: bubble_top.saturating_sub(header_height),
            height: header_height,
            ..area
        };
        let title = Rect {
            y: if header_height > 0 { header.y } else { bubble_top }.saturating_sub(1),
            height: 1,
            ..area
        };

        Self {
            area,
            footer,
            hint,
            input,
            bubble,
            checks,
            header,
            title,
        }
    }

    fn header_height(view: &View, area: Rect) -> u16 {
        if area.height >= MIN_HEADER_SCREEN
            && !view.sidebar.shown()
            && !view.agents.members.is_empty()
            && (view.panes.pane == Pane::Chat || view.layout.wide_split)
        {
            let compact = header_rows(view.member_harnesses(), view.agents.members.len()) + 1;

            // the expanded tokens box: the header grows for it, the stream gives the rows
            view.expanded_header_rows(area)
                .map_or(compact, |rows| rows.max(compact))
        } else {
            0
        }
    }
}

/// Text rows of the empty prompt in AREA: 1/4 of the rows, max. `MIN_INPUT_ROWS`; 1 on a short
/// screen in the changes, merge and files views; $`CODEHEAD_PROMPT_ROWS` over both.
fn least_rows(view: &View, area: Rect) -> u16 {
    if let Some(rows) = crate::infra::config::prompt_rows() {
        return rows.min(INPUT_ROWS);
    }

    if view.compact() {
        1
    } else {
        MIN_INPUT_ROWS.min(area.height / 4).max(1)
    }
}

/// The chat search's rows in AREA, right above row BOTTOM (0 rows: closed or 0 chat shown).
fn search_rect(view: &View, area: Rect, bottom: u16) -> Rect {
    // 2 rows: the query, the agent row
    let height = 2 * u16::from(view.find.open && (view.panes.pane == Pane::Chat || view.layout.wide_split));

    Rect {
        x: area.x,
        y: bottom.saturating_sub(height),
        width: area.width.saturating_sub(1),
        height,
    }
}

/// The checks box right of BUBBLE (SIDE columns, 0: off): as high as the bubble, 1 column gap.
fn checks_rect(bubble: Rect, side: u16) -> Rect {
    Rect {
        x: bubble.right() + u16::from(side > 0),
        width: side.saturating_sub(1),
        ..bubble
    }
}

pub(super) struct ActivityLayout {
    pub(super) flow_rows: Vec<u16>,
    pub(super) flow: Rect,
    pub(super) ship: Rect,
    pub(super) monitors: Rect,
    pub(super) subagents: Rect,
    pub(super) subthreads: Rect,
    pub(super) stream: Rect,
    /// The chat search's row, right below the stream (0 rows: closed).
    pub(super) search: Rect,
}

impl ActivityLayout {
    pub(super) fn new(view: &mut View, prompt: &PromptLayout) -> Self {
        let area = prompt.area;
        let flow_rows: Vec<u16> = view
            .flowbars
            .iter()
            .map(|flow| flow.rows(area.width, area.height / 2))
            .collect();
        let flow_height = flow_rows.iter().sum::<u16>().min(area.height / 2);
        let flow = Rect {
            y: prompt.title.y.saturating_sub(flow_height),
            height: flow_height,
            ..area
        };
        let ship_height = view.ship_row.rows(area.width, area.height / 3);
        let ship = Rect {
            y: flow.y.saturating_sub(ship_height),
            height: ship_height,
            ..area
        };

        // the open box shows a watch's live output: 2/3 of the area, the stream keeps 1/3
        let monitor_share = if view.monitors.open() {
            area.height * 2 / 3
        } else {
            area.height / 3
        };

        let monitor_height = view.monitors.rows(area.width, monitor_share);
        let monitors = Rect {
            y: ship.y.saturating_sub(monitor_height),
            height: monitor_height,
            ..area
        };
        let subagent_height = view.subagents.rows(&view.thread.subs, area.width, area.height / 3);
        let subagents = Rect {
            y: monitors.y.saturating_sub(subagent_height),
            height: subagent_height,
            ..area
        };
        let subthread_height = view.subthreads.rows(area.width, area.height / 3);
        let subthreads = Rect {
            y: subagents.y.saturating_sub(subthread_height),
            height: subthread_height,
            ..area
        };
        let search = search_rect(view, area, subthreads.y);
        let stream = Rect {
            height: search.y.saturating_sub(area.y),
            ..area
        };

        Self {
            flow_rows,
            flow,
            ship,
            monitors,
            subagents,
            subthreads,
            stream,
            search,
        }
    }
}

impl View {
    /// Harnesses of the thread's agents (the roster's), each once: the tokens box's groups.
    pub(super) fn member_harnesses(&self) -> usize {
        let mut harnesses: Vec<&str> = self
            .agents
            .members
            .iter()
            .filter_map(|name| self.agents.roster.iter().find(|agent| agent.name == *name))
            .map(|agent| agent.harness.as_str())
            .collect();

        harnesses.sort_unstable();
        harnesses.dedup();
        harnesses.len()
    }
}
