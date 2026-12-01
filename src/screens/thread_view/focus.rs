use super::{AgentsFocus, Pane, Region, View};

impl View {
    /// ctrl+m: the keys to the prompt; every box, filter and dropdown that holds them lets go.
    pub(super) fn focus_prompt(&mut self) {
        self.menu = None;
        self.notes_panel = None;
        self.ide.ide_pick = None;
        self.agents.agents_focus = None;
        self.find.focus = false;
        self.sidebar.keys = false;
        self.flowbars
            .iter_mut()
            .for_each(crate::features::flows::flow_bar::FlowBar::close);
        self.ask.focus = false;
        self.panes.prompt_focus = self.panes.pane != Pane::Chat;
        self.stream.dirty = true;
    }

    /// The agents box has the keys, AGENT highlighted (None: the one a message goes to now).
    pub(super) fn focus_agents(&mut self, agent: Option<&str>) {
        if self.agents.order.is_empty() {
            self.toast("0 agents on the thread · @name in the prompt brings one in");
            return;
        }

        let want = agent.map(String::from).or_else(|| self.default_to().into_iter().next());
        let at = want
            .and_then(|name| self.agents.order.iter().position(|agent| *agent == name))
            .unwrap_or(0);

        self.agents.agents_focus = Some(AgentsFocus {
            at,
            ..Default::default()
        });
        self.find.focus = false;
        self.sidebar.keys = false;
        self.flowbars
            .iter_mut()
            .for_each(crate::features::flows::flow_bar::FlowBar::close);

        // the box shows in the chat (and next to a wide changes view)
        if self.panes.pane != Pane::Chat && !self.layout.wide_split {
            self.set_pane(Pane::Chat);
        }

        self.stream.dirty = true;
    }

    /// The regions tab walks, as they lie on screen, left to right, then top to bottom: the
    /// sidebar (the threads, the agents below them), the view (changes: its panel, the repo tabs,
    /// the review; merge; files), then the chat column down to the prompt (the agents box, an
    /// open question, the prompt). Shift+tab: the same way back.
    pub(super) fn regions(&self) -> Vec<Region> {
        let mut regions = Vec::new();
        let agents = !self.agents.order.is_empty() && (self.panes.pane == Pane::Chat || self.layout.wide_split);

        if self.sidebar.has_list() {
            regions.push(Region::Threads);
        }

        if agents && self.sidebar.shown() {
            regions.push(Region::Agents);
        }

        if self.panes.pane != Pane::Chat {
            push_view_regions(self, &mut regions);
        }

        if agents && !self.sidebar.shown() {
            regions.push(Region::Agents);
        }

        if !self.thread.asks.is_empty() {
            regions.push(Region::Ask);
        }

        regions.push(Region::Prompt);

        regions
    }

    /// The region with the keys.
    pub(super) fn region(&self) -> Region {
        if self.sidebar.keys && self.sidebar.has_list() {
            Region::Threads
        } else if self.agents.agents_focus.is_some() {
            Region::Agents
        } else if self.ask.focus && !self.thread.asks.is_empty() {
            Region::Ask
        } else if self.panes.pane != Pane::Chat && !self.panes.prompt_focus {
            view_region(self)
        } else {
            Region::Prompt
        }
    }

    /// The keys to REGION; every box, bar and dropdown that holds them lets go.
    pub(super) fn set_region(&mut self, region: Region) {
        self.agents.agents_focus = None;
        self.ask.focus = false;
        self.checkout_state.repo_focus = false;
        self.checkout_state.branch_focus = false;
        self.find.focus = false;
        self.sidebar.keys = region == Region::Threads;
        self.flowbars
            .iter_mut()
            .for_each(crate::features::flows::flow_bar::FlowBar::close);
        let side = self.panes.pane != Pane::Chat;

        match region {
            Region::Prompt | Region::Threads => self.panes.prompt_focus = side,
            Region::View | Region::Panel => {
                focus_view_region(self, region);
            }
            Region::Repos => {
                self.panes.prompt_focus = false;
                self.checkout_state.repo_focus = true;
            }
            Region::Ask => {
                self.panes.prompt_focus = side;
                self.ask.focus = true;
            }
            Region::Agents => {
                self.panes.prompt_focus = side;
                self.focus_agents(None);
            }
        }

        self.stream.dirty = true;
    }

    /// Tab (STEP 1) / shift+tab (STEP -1): the next / previous region.
    pub(super) fn cycle(&mut self, step: isize) {
        let regions = self.regions();
        let at = regions.iter().position(|region| *region == self.region()).unwrap_or(0) as isize;
        let to = regions[(at + step).rem_euclid(regions.len() as isize) as usize];

        self.set_region(to);
    }

    /// Tab stays inside: a dropdown of the prompt, shell mode (completion), the shell dir input,
    /// the history search, a text box of a view (a comment, the commit message, a filter, a PR
    /// title / body).
    pub(super) fn tab_is_local(&mut self) -> bool {
        match self.region() {
            Region::Prompt => {
                self.prompt_dropdown()
                    || self.shell_mode()
                    || self.shell_state.cwd_edit.is_some()
                    || self.prompt.hist.is_open()
            }
            Region::View | Region::Panel => match self.panes.pane {
                Pane::Changes => self.panes.changes.typing(),
                Pane::Merge => self.merge_state.merge.typing(),
                Pane::Files => self.panes.files.typing(),
                Pane::Chat => false,
            },
            _ => false,
        }
    }
}

/// The panel is left of the review, the repo tabs above it.
fn push_view_regions(view: &View, regions: &mut Vec<Region>) {
    if view.panes.pane == Pane::Changes && view.panes.changes.panel_shown() {
        regions.push(Region::Panel);
    }

    if view.panes.pane == Pane::Changes && view.checkout_state.checkouts.len() > 1 {
        regions.push(Region::Repos);
    }

    regions.push(Region::View);
}

fn view_region(view: &View) -> Region {
    if view.panes.pane == Pane::Changes && view.checkout_state.repo_focus {
        Region::Repos
    } else if view.panes.pane == Pane::Changes && view.panes.changes.panel_focus() {
        Region::Panel
    } else {
        Region::View
    }
}

fn focus_view_region(view: &mut View, region: Region) {
    view.panes.prompt_focus = false;

    if view.panes.pane == Pane::Changes {
        view.panes.changes.focus_panel(region == Region::Panel);
    }
}
