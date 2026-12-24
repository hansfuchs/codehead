use super::{Card, Path, PathBuf, TextArea, repo_name, theme};
use crate::engine::store::Thread;

impl Form {
    pub(super) fn open(id: &str, cards: &[Card], roster: &[String]) -> Option<Form> {
        let thread = crate::engine::store::load(id)?;

        let auto = crate::domain::threads::repo_root(Path::new(&thread.dir)).or_else(|| {
            thread
                .worktree
                .as_deref()
                .and_then(|worktree| crate::domain::threads::repo_root(Path::new(worktree)))
        });

        let mut repos: Vec<Option<String>> = vec![None];

        for repo in cards
            .iter()
            .filter_map(|card| card.repo.as_ref())
            .map(|repo| repo.display().to_string())
            .chain(thread.repo.clone())
        {
            push_repo(auto.as_ref(), &mut repos, repo);
        }

        repos[1..].sort_by_key(|repo| repo.as_deref().map(|path| repo_name(Path::new(path))));
        let repo_i = thread
            .repo
            .as_ref()
            .and_then(|repo| repos.iter().position(|pick| pick.as_ref() == Some(repo)))
            .unwrap_or(0);
        let mut title = TextArea::new(true, "title");

        title.style = Some(theme::text());
        title.set_text(first_line(&thread.title));
        let mut agents: Vec<(String, bool)> = thread.agents.iter().map(|agent| (agent.clone(), true)).collect();

        for agent in roster {
            ensure_roster_agent(&mut agents, agent);
        }

        Some(build_form(&thread, auto, repos, repo_i, title, agents))
    }
    pub(super) fn n_rows(&self) -> usize {
        3 + self.links.len() + self.agents.len()
    }

    /// The sandbox access row: the last.
    pub(super) fn access_row(&self) -> usize {
        self.n_rows() - 1
    }

    pub(super) fn open_access(&mut self) {
        let Some(thread) = crate::engine::store::load(&self.id) else {
            return;
        };

        let mut fixed = vec![thread.work_dir()];

        fixed.extend(
            thread
                .checkouts
                .iter()
                .map(|checkout| std::path::PathBuf::from(&checkout.dir)),
        );
        self.access_panel = Some(crate::ui::access_panel::Panel::open(
            &self.title.text(),
            Some(&self.id),
            &self.access,
            &fixed,
        ));
    }

    /// A key / click of the open access panel: a save keeps the access for the form's save.
    pub(super) fn access_pick(&mut self, pick: crate::ui::access_panel::Pick) {
        use crate::ui::access_panel::Pick;

        match pick {
            Pick::Stay => {}
            Pick::Close => self.access_panel = None,
            Pick::Save(access) => {
                self.access = access;
                self.access_panel = None;
            }
        }

        // the panel may have saved a repo default
        if self.access_panel.is_none()
            && let Some(thread) = crate::engine::store::load(&self.id)
        {
            self.access_defaults = access_defaults(&thread);
        }
    }

    /// TEXT pasted: the access panel's path input, else the title.
    pub(super) fn paste(&mut self, text: &str) {
        match self.access_panel.as_mut() {
            Some(panel) => panel.paste(text),
            None if self.row == 0 => self.title.insert(text),
            None => {}
        }
    }

    fn picked_agents(&self) -> Vec<String> {
        self.agents
            .iter()
            .filter(|agent| agent.1)
            .map(|agent| agent.0.clone())
            .collect()
    }

    pub(super) fn save(&mut self) -> FormOut {
        let agents = self.picked_agents();

        if agents.is_empty() {
            self.error = Some("1 agent at least".into());
            return FormOut::Stay;
        }

        if self.title.text().trim().is_empty() {
            self.error = Some("title required".into());
            self.row = 0;
            return FormOut::Stay;
        }

        let mut edit = crate::domain::threads::Edit {
            title: self.title.text(),
            repo: self.repos.get(self.repo_i).cloned().flatten(),
            checkouts: self
                .links
                .iter()
                .filter(|link| link.1)
                .map(|link| link.0.clone())
                .collect(),
            agents,
            access: self.access.clone(),
        };

        if let Some(now) = crate::engine::store::load(&self.id) {
            keep_changes(&self.opened, &now, &mut edit);
        }

        FormOut::Save(self.id.clone(), edit)
    }
}

fn ensure_roster_agent(agents: &mut Vec<(String, bool)>, agent: &String) {
    if !agents.iter().any(|(name, _)| name == agent) {
        agents.push((agent.clone(), false));
    }
}

/// What the owner left as it was at the form's open (OPENED) takes its value of NOW: a title, access, agent or
/// checkout that changed meanwhile stays.
fn keep_changes(opened: &Thread, now: &Thread, edit: &mut crate::domain::threads::Edit) {
    if edit.title == first_line(&opened.title) {
        edit.title = first_line(&now.title).into();
    }

    if edit.repo == opened.repo {
        edit.repo.clone_from(&now.repo);
    }

    if edit.access == opened.access {
        edit.access.clone_from(&now.access);
    }

    if edit.agents == opened.agents {
        edit.agents.clone_from(&now.agents);
    } else {
        edit.agents
            .retain(|agent| now.agents.contains(agent) || !opened.agents.contains(agent));

        let joined: Vec<_> = now
            .agents
            .iter()
            .filter(|agent| !opened.agents.contains(agent) && !edit.agents.contains(agent))
            .cloned()
            .collect();

        edit.agents.extend(joined);
    }

    let linked = now
        .checkouts
        .iter()
        .filter(|checkout| !opened.checkouts.contains(checkout))
        .map(|checkout| checkout.dir.clone());

    edit.checkouts.extend(linked);
}

fn first_line(title: &str) -> &str {
    title.lines().next().unwrap_or_default()
}

fn push_repo(auto: Option<&PathBuf>, repos: &mut Vec<Option<String>>, repo: String) {
    if !repos.contains(&Some(repo.clone())) && Some(repo.as_str()) != auto.as_ref().and_then(|auto| auto.to_str()) {
        repos.push(Some(repo));
    }
}

fn build_form(
    thread: &Thread,
    auto: Option<PathBuf>,
    repos: Vec<Option<String>>,
    repo_i: usize,
    title: TextArea,
    agents: Vec<(String, bool)>,
) -> Form {
    Form {
        id: thread.id.clone(),
        opened: thread.clone(),
        title,
        repos,
        auto: auto.map_or_else(|| "outside git".into(), |repo| repo_name(&repo)),
        repo_i,
        links: thread
            .checkouts
            .iter()
            .map(|checkout| (checkout.dir.clone(), true))
            .collect(),
        agents,
        access: thread.access.clone(),
        access_defaults: access_defaults(thread),
        access_panel: None,
        row: 0,
        error: None,
    }
}

/// The sandbox defaults of THREAD: the settings', its repo's on top.
fn access_defaults(thread: &Thread) -> crate::domain::sandbox_access::Access {
    let repo = crate::domain::threads::repo_of_thread_store(thread);

    crate::domain::sandbox_access::defaults_in(&crate::infra::config::sandbox(), repo.as_deref())
}

/// The edit form of a thread: title, repo (←→), linked repos and agents (space: on / off).
pub(super) struct Form {
    pub(super) id: String,
    /// The thread as the form opened: a save writes only what the owner changed.
    opened: Thread,
    pub(super) title: TextArea,
    /// Repo picks: None = the repo of its dirs (AUTO).
    pub(super) repos: Vec<Option<String>>,
    pub(super) auto: String,
    pub(super) repo_i: usize,
    pub(super) links: Vec<(String, bool)>,
    pub(super) agents: Vec<(String, bool)>,
    /// The last row: the thread's own sandbox access; its defaults are read at open, 0 file read per frame.
    pub(super) access: crate::domain::sandbox_access::Access,
    pub(super) access_defaults: crate::domain::sandbox_access::Access,
    pub(super) access_panel: Option<crate::ui::access_panel::Panel>,
    pub(super) row: usize,
    pub(super) error: Option<String>,
}

pub(super) enum FormOut {
    Stay,
    Close,
    Save(String, crate::domain::threads::Edit),
}
