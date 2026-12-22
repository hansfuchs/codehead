use super::{AgentsFocus, Pane, Region, View};

impl View {
    /// The agents box has the keys, AGENT highlighted (None: the one a message goes to now).
    pub(super) fn focus_agents(&mut self, agent: Option<&str>) {
        if self.agents.order.is_empty() {
            self.toast("0 agents on the thread · @name in the prompt brings one in");
            return;
        }

        self.remember_region();

        let want = agent.map(String::from).or_else(|| self.default_to().into_iter().next());
        let at = want
            .and_then(|name| self.agents.order.iter().position(|agent| *agent == name))
            .unwrap_or(0);

        self.agents.agents_focus = Some(AgentsFocus {
            at,
            ..Default::default()
        });
        self.stream.cursor = None;
        self.find.focus = false;
        self.sequence_bars
            .iter_mut()
            .for_each(crate::features::sequences::sequence_bar::SequenceBar::close);

        // the box shows in the chat tab only
        if self.side_view() {
            self.set_pane(Pane::Chat);
        }

        self.stream.dirty = true;
    }

    /// The regions tab walks, left to right, then top to bottom: the view, then the chat column down to the prompt.
    pub(super) fn regions(&self) -> Vec<Region> {
        let mut regions = Vec::new();

        if self.side_view() {
            push_view_regions(self, &mut regions);
        } else if !self.agents.slots.borrow().is_empty() {
            regions.push(Region::Agents);
        }

        if !self.thread.asks.is_empty() {
            regions.push(Region::Ask);
        }

        if self.layout.stream_rect.height > 0 && self.has_sections() {
            regions.push(Region::Sections);
        }

        regions.push(Region::Prompt);

        regions
    }

    /// The tab's content has the keys (the chat: its prompt), not the agents box, not the prompt right of a view.
    pub(super) fn tab_keys(&self) -> bool {
        match self.region() {
            Region::Agents => false,
            Region::Prompt | Region::Ask | Region::Sections => !self.side_view(),
            Region::View | Region::Terminal | Region::Panel | Region::Repos => true,
        }
    }

    /// The region with the keys.
    pub(super) fn region(&self) -> Region {
        let code = self.panes.pane == Pane::Code;

        if code && self.panes.code.floats() {
            Region::Terminal
        } else if self.agents.agents_focus.is_some() {
            Region::Agents
        } else if self.ask.focus && !self.thread.asks.is_empty() {
            Region::Ask
        } else if self.stream.cursor.is_some() {
            Region::Sections
        } else if code && !self.panes.prompt_focus && self.panes.code.terminal_keys() {
            Region::Terminal
        } else if self.side_view() && !self.panes.prompt_focus {
            view_region(self)
        } else {
            Region::Prompt
        }
    }

    /// The keys to REGION; every box, bar and dropdown that holds them lets go.
    pub(super) fn set_region(&mut self, region: Region) {
        if self.panes.pane == Pane::Code {
            self.code_region(self.code_keys(), region);
        }

        if region == Region::Agents {
            self.remember_region();
        } else {
            self.agents.before = None;
        }

        self.agents.agents_focus = None;
        self.ask.focus = false;
        self.checkout_state.repo_focus = false;
        self.checkout_state.branch_focus = false;
        self.stream.cursor = None;
        self.find.focus = false;
        self.sequence_bars
            .iter_mut()
            .for_each(crate::features::sequences::sequence_bar::SequenceBar::close);
        let side = self.side_view();

        match region {
            Region::Prompt => self.panes.prompt_focus = side,
            Region::View | Region::Panel => {
                focus_view_region(self, region);
            }
            Region::Terminal => self.panes.prompt_focus = false,
            Region::Repos => {
                self.panes.prompt_focus = false;
                self.checkout_state.repo_focus = true;
            }
            Region::Ask => {
                self.panes.prompt_focus = side;
                self.ask.focus = true;
            }
            Region::Sections => {
                self.panes.prompt_focus = side;
                self.focus_sections();
            }
            Region::Agents => {
                self.panes.prompt_focus = side;
                self.focus_agents(None);
            }
        }

        self.stream.dirty = true;
    }

    /// The keys are about to go to the agents box: where `leave_agents` brings them back to.
    fn remember_region(&mut self) {
        let region = self.region();

        if self.agents.before.is_none() && region != Region::Agents {
            self.agents.before = Some(region);
        }
    }

    /// The keys out of the agents box, back where they came from (else the prompt).
    pub(super) fn leave_agents(&mut self) {
        let back = self.agents.before.take().unwrap_or(Region::Prompt);

        self.set_region(back);
    }

    /// The owner picked PANE (its key, its tab): the keys go there. The code tab: its editor.
    pub(super) fn go_to(&mut self, pane: Pane) {
        self.agents.agents_focus = None;
        self.ide.ide_pick = None;
        self.stream.cursor = None;

        if pane == Pane::Code {
            self.open_code();
            return;
        }

        self.set_pane(pane);
        self.panes.prompt_focus = false;
    }

    /// Tab (STEP 1) / shift+tab (STEP -1): the next / previous region.
    pub(super) fn cycle(&mut self, step: isize) {
        let regions = self.regions();
        let at = regions.iter().position(|region| *region == self.region()).unwrap_or(0) as isize;
        let to = regions[(at + step).rem_euclid(regions.len() as isize) as usize];

        self.set_region(to);
    }

    /// Tab stays inside: a prompt dropdown, shell mode, the shell dir input, the history search, a view's text box.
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
                Pane::Code | Pane::Chat => false,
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

    // the editor takes tab itself: tab never walks into it, esc does
    if view.panes.pane != Pane::Code {
        regions.push(Region::View);
    }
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
