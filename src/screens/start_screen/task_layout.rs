use super::{App, CARD_H, Field, Rect};

/// The new-thread form top to bottom: per section a label band, its field rows, a blank row.
/// The first-run form: 0 rows for the drafts, the title, the boxes, issue, access and notes.
#[derive(Clone, Copy)]
pub(super) struct TaskLayout {
    pub(super) n_notes: usize,
    pub(super) r_drafts: Rect,
    pub(super) l_prompt: Rect,
    pub(super) i_prompt: Rect,
    pub(super) l_title: Rect,
    pub(super) i_title: Rect,
    pub(super) l_where: Rect,
    pub(super) repo_row: Rect,
    /// The row `space` and its note (a repo in 0 space while spaces exist).
    pub(super) space_row: Rect,
    pub(super) info: Rect,
    pub(super) opts: Rect,
    pub(super) l_issue: Rect,
    pub(super) issue_row: Rect,
    pub(super) l_access: Rect,
    pub(super) access_row: Rect,
    pub(super) l_agents: Rect,
    pub(super) r_agents: Rect,
    pub(super) l_notes: Rect,
    pub(super) notes: Rect,
    pub(super) start: Rect,
    /// Rows of the form below its viewport (a low screen).
    pub(super) below: u16,
}

/// Rows from the top of an area down: each `take` the next H rows (cut at the area's bottom).
struct Stack {
    area: Rect,
    y: u16,
    /// Rows of the form above the area: scrolled out.
    skip: u16,
}

impl Stack {
    fn take(&mut self, height: u16) -> Rect {
        let above = height.min(self.skip);

        self.skip -= above;
        let height = height - above;
        let height = height.min(self.area.bottom().saturating_sub(self.y));
        let rect = Rect {
            y: self.y,
            height,
            ..self.area
        };

        self.y += height;

        rect
    }

    /// A section (SHOWN 1, else 0 rows): its label band, ROWS field rows, a blank row below.
    fn section(&mut self, shown: u16, rows: u16) -> (Rect, Rect) {
        let rows = rows * shown;
        let label = self.take(shown);
        let fields = self.take(rows);

        self.take(shown);
        (label, fields)
    }
}

impl App {
    /// Rows of "works in": the space row + a blank (`space_h`), the branch row (`branch_h`, a git
    /// repo only), all of it with the repo row and the 2 branch boxes (`works_h`).
    fn works_heights(&self, full: u16) -> (u16, u16, u16) {
        let branch_h = u16::from(!self.repository.wheres.is_empty());
        let space_h = 2 * u16::from(self.space_row_shown());

        (space_h, branch_h, 1 + space_h + branch_h + 2 * branch_h * full)
    }

    /// The form in AREA. Too low for all of it: the start row stays at the bottom, the rows above
    /// it scroll by whole sections until the section with the keys shows.
    pub(super) fn task_layout(&self, area: Rect) -> TaskLayout {
        let whole = self.task_rows(
            area,
            Rect {
                height: u16::MAX / 2,
                ..area
            },
            0,
        );
        let start_h = whole.start.height;
        if whole.start.bottom() <= area.bottom() || area.height <= start_h {
            return self.task_rows(area, area, 0);
        }

        let view = Rect {
            height: area.height - start_h,
            ..area
        };
        let (top, bottom) = whole.section_of(self.compose.field);
        let least = bottom.saturating_sub(view.bottom()).min(top - area.y);
        let skip = whole
            .tops()
            .into_iter()
            .map(|y| y - area.y)
            .filter(|skip| *skip >= least)
            .min()
            .unwrap_or(0);

        TaskLayout {
            start: Rect {
                y: view.bottom(),
                height: start_h,
                ..area
            },
            below: (whole.start.y - 1).saturating_sub(view.bottom() + skip),
            ..self.task_rows(area, view, skip)
        }
    }

    /// The picked notes (5 at most, then `+N`), the files that come with the thread.
    fn note_rows(&self) -> u16 {
        let picked = self.note_list.selected.len();

        picked.min(5) as u16 + u16::from(picked > 5) + self.compose.carry.len().min(5) as u16
    }

    /// The rows for a form of AREA's height, the first SKIP ones left out, cut at VIEW.
    fn task_rows(&self, area: Rect, view: Rect, skip: u16) -> TaskLayout {
        let full = u16::from(!self.compose.simple);
        let title_rows = (self.compose.title.rows_for(area.width.saturating_sub(2)) as u16).min(3) * full;
        let note_rows = self.note_rows();
        let (space_h, branch_h, works_h) = self.works_heights(full);

        // the issue row (a tracker)
        let issue_h = u16::from(self.issue_row_shown()) * full;
        let agents_shown = u16::from(!self.compose.sidebar.shown());

        // the start row + the login warning (a picked agent signed out)
        let start_h = 1 + u16::from(self.login_warning().is_some());

        // the drafts row and a blank row below it; a section: label + rows + blank
        let section = |shown: u16, rows: u16| shown * (rows + 2);
        let fixed = 2 * full
            + 2
            + section(full, title_rows)
            + section(1, works_h)
            + section(issue_h, 1)
            + section(full, 1)
            + section(full, note_rows)
            + start_h;

        let agents_h = task_agent_height(self, area, area.height.saturating_sub(fixed + 4));
        let free = area.height.saturating_sub(fixed + section(agents_shown, agents_h));

        let mut stack = Stack {
            area: view,
            y: view.y,
            skip,
        };
        let r_drafts = stack.take(full);

        stack.take(full);
        let (l_prompt, i_prompt) = stack.section(1, prompt_height(free));
        let (l_title, i_title) = stack.section(full, title_rows);
        let l_where = stack.take(1);
        let [repo_row, space_row, info, opts] =
            [1, space_h, branch_h, 2 * branch_h * full].map(|rows| stack.take(rows));

        stack.take(1);
        let (l_issue, issue_row) = stack.section(issue_h, 1);
        let (l_access, access_row) = stack.section(full, 1);
        let (l_agents, r_agents) = stack.section(agents_shown, agents_h);
        let (l_notes, notes) = stack.section(full, note_rows);

        TaskLayout {
            n_notes: self.note_list.selected.len(),
            r_drafts,
            l_prompt,
            i_prompt,
            l_title,
            i_title,
            l_where,
            repo_row,
            space_row,
            info,
            opts,
            l_issue,
            issue_row,
            l_access,
            access_row,
            l_agents,
            r_agents,
            l_notes,
            notes,
            start: stack.take(start_h),
            below: 0,
        }
    }
}

impl TaskLayout {
    /// The first row of each section.
    fn tops(&self) -> [u16; 8] {
        [
            self.r_drafts.y,
            self.l_prompt.y,
            self.l_title.y,
            self.l_where.y,
            self.l_issue.y,
            self.l_access.y,
            self.l_agents.y,
            self.l_notes.y,
        ]
    }

    /// The rows (top, bottom) of the section FIELD is in.
    fn section_of(&self, field: Field) -> (u16, u16) {
        let (label, rows) = match field {
            Field::Drafts => (self.r_drafts, self.r_drafts),
            Field::Prompt | Field::Devices => (self.l_prompt, self.i_prompt),
            Field::Title => (self.l_title, self.i_title),
            Field::Repo | Field::Space | Field::Where | Field::Opts => (self.l_where, self.opts),
            Field::Issue => (self.l_issue, self.issue_row),
            Field::Access => (self.l_access, self.access_row),
            Field::Agents => (self.l_agents, self.r_agents),
            Field::Notes => (self.l_notes, self.notes),
        };

        (label.y, rows.bottom())
    }
}

fn task_agent_height(app: &App, area: Rect, available: u16) -> u16 {
    // a wide screen: the agents in the sidebar, 0 rows of the form
    if app.compose.sidebar.shown() {
        0
    } else if app.agent_list.agents.is_empty() {
        1
    } else {
        let grid = app.agent_grid(area.width);
        let view = grid
            .height
            .min(2 * (CARD_H as usize + 1))
            .min(available.max(CARD_H + 1) as usize);

        // only the rows the cards fill: the rest goes to the prompt
        match grid
            .places
            .iter()
            .find(|&&(i, _, _)| i == app.compose.pick_cursor)
            .or(grid.places.first())
        {
            Some(&(_, _, top)) => {
                let off = crate::ui::cards::scroll(&grid, top, CARD_H, app.compose.pick_offset, view);

                crate::ui::cards::used(&grid, CARD_H, off, view).max(1) as u16
            }
            None => view as u16,
        }
    }
}

/// The prompt: 2/3 of the FREE rows (the rest stays empty below the form), min. 2 rows; a form
/// that scrolls: 4.
fn prompt_height(free: u16) -> u16 {
    if free < 2 { 4 } else { (free * 2 / 3).max(free.min(3)) }
}
