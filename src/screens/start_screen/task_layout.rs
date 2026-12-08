use super::{App, CARD_H, Rect};

/// The new-thread form top to bottom: per section a label band, its field rows, a blank row.
/// The first-run form: 0 rows for the drafts, the title, the boxes, project, access and notes.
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
    pub(super) info: Rect,
    pub(super) opts: Rect,
    pub(super) l_proj: Rect,
    pub(super) proj_row: Rect,
    pub(super) l_access: Rect,
    pub(super) access_row: Rect,
    pub(super) l_agents: Rect,
    pub(super) r_agents: Rect,
    pub(super) l_notes: Rect,
    pub(super) notes: Rect,
    pub(super) start: Rect,
}

/// Rows from the top of an area down: each `take` the next H rows (cut at the area's bottom).
struct Stack {
    area: Rect,
    y: u16,
}

impl Stack {
    fn take(&mut self, height: u16) -> Rect {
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
    pub(super) fn task_layout(&self, area: Rect) -> TaskLayout {
        let full = u16::from(!self.compose.simple);
        let title_rows = (self.compose.title.rows_for(area.width.saturating_sub(2)) as u16).min(3) * full;
        let n_notes = self.note_list.selected.len();
        let note_rows = n_notes.min(5) as u16 + u16::from(n_notes > 5) + self.compose.carry.len().min(5) as u16;

        // works in: repo, the branch row + its 2 boxes (a git repo only)
        let branch_h = u16::from(!self.repository.wheres.is_empty());
        let works_h = 1 + branch_h + 2 * branch_h * full;

        // the issue row (a tracker), else the projects row (1+ project)
        let proj_h = u16::from(self.place_row().is_some()) * full;

        let agents_shown = u16::from(!self.compose.sidebar.shown());

        // the start row + the login warning (a picked agent signed out)
        let start_h = 1 + u16::from(self.login_warning().is_some());

        // the drafts row and a blank row below it; a section: label + rows + blank
        let section = |shown: u16, rows: u16| shown * (rows + 2);
        let fixed = 2 * full
            + 2
            + section(full, title_rows)
            + section(1, works_h)
            + section(proj_h, 1)
            + section(full, 1)
            + section(full, note_rows)
            + start_h;

        let agents_h = task_agent_height(self, area, area.height.saturating_sub(fixed + 2 + 2));
        let free = area.height.saturating_sub(fixed + section(agents_shown, agents_h));

        // the prompt: 2/3 of the free rows (the rest stays empty below the form), min. 2 rows:
        // on a low screen the rows below the prompt get cut, never the prompt
        let prompt_h = (free * 2 / 3).max(free.min(3)).max(2);

        let mut stack = Stack { area, y: area.y };
        let drafts_and_blank = stack.take(2 * full);
        let r_drafts = Rect {
            height: full,
            ..drafts_and_blank
        };
        let (l_prompt, i_prompt) = stack.section(1, prompt_h);
        let (l_title, i_title) = stack.section(full, title_rows);
        let (l_where, works) = stack.section(1, works_h);
        let (l_proj, proj_row) = stack.section(proj_h, 1);
        let (l_access, access_row) = stack.section(full, 1);
        let (l_agents, r_agents) = stack.section(agents_shown, agents_h);
        let (l_notes, notes) = stack.section(full, note_rows);
        let start = stack.take(start_h);

        let [repo_row, info, opts] = works_rows(works, branch_h, full);

        TaskLayout {
            n_notes,
            r_drafts,
            l_prompt,
            i_prompt,
            l_title,
            i_title,
            l_where,
            repo_row,
            info,
            opts,
            l_proj,
            proj_row,
            l_access,
            access_row,
            l_agents,
            r_agents,
            l_notes,
            notes,
            start,
        }
    }
}

/// The rows of "works in": the repo, the branch (a git repo), its 2 boxes (the full form).
fn works_rows(works: Rect, branch_h: u16, full: u16) -> [Rect; 3] {
    let row = |i: u16, height: u16| Rect {
        y: works.y + i,
        height: height.min(works.height.saturating_sub(i)),
        ..works
    };

    [row(0, 1), row(1, branch_h), row(2, 2 * branch_h * full)]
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
