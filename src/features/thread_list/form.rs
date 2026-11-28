use super::{Card, Path, PathBuf, TextArea, repo_name, theme};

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
        title.set_text(thread.title.lines().next().unwrap_or_default());
        let mut agents: Vec<(String, bool)> = thread.agents.iter().map(|agent| (agent.clone(), true)).collect();

        for agent in roster {
            ensure_roster_agent(&mut agents, agent);
        }

        Some(build_form(&thread, auto, repos, repo_i, title, agents))
    }
    pub(super) fn n_rows(&self) -> usize {
        3 + self.projs.len() + self.links.len() + self.agents.len()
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
    pub(super) fn save(&mut self) -> FormOut {
        save_form(self)
    }
}

fn ensure_roster_agent(agents: &mut Vec<(String, bool)>, agent: &String) {
    if !agents.iter().any(|(name, _)| name == agent) {
        agents.push((agent.clone(), false));
    }
}

fn save_form(form: &mut Form) -> FormOut {
    let agents: Vec<String> = form
        .agents
        .iter()
        .filter(|agent| agent.1)
        .map(|agent| agent.0.clone())
        .collect();

    if agents.is_empty() {
        form.error = Some("1 agent at least".into());
        return FormOut::Stay;
    }

    if form.title.text().trim().is_empty() {
        form.error = Some("title required".into());
        form.row = 0;
        return FormOut::Stay;
    }

    let edit = crate::domain::threads::Edit {
        title: form.title.text(),
        repo: form.repos.get(form.repo_i).cloned().flatten(),
        checkouts: form
            .links
            .iter()
            .filter(|link| link.1)
            .map(|link| link.0.clone())
            .collect(),
        agents,
        access: form.access.clone(),
        projects: (!form.projs[0].1).then(|| {
            form.projs
                .iter()
                .skip(1)
                .filter(|project| project.1)
                .map(|project| project.0.clone())
                .collect()
        }),
    };

    FormOut::Save(form.id.clone(), edit)
}

fn push_repo(auto: Option<&PathBuf>, repos: &mut Vec<Option<String>>, repo: String) {
    if !repos.contains(&Some(repo.clone())) && Some(repo.as_str()) != auto.as_ref().and_then(|auto| auto.to_str()) {
        repos.push(Some(repo));
    }
}

fn build_form(
    thread: &crate::engine::store::Thread,
    auto: Option<PathBuf>,
    repos: Vec<Option<String>>,
    repo_i: usize,
    title: TextArea,
    agents: Vec<(String, bool)>,
) -> Form {
    let all = crate::domain::threads::repo_of_thread_store(thread)
        .map_or_default(|repo| crate::domain::projects::list(&repo));
    let mut projs: Vec<(String, bool)> = vec![("auto".into(), !thread.owner_choices.projects_set)];

    for project in all
        .iter()
        .filter(|project| !project.done || thread.projects.contains(&project.slug))
    {
        projs.push((project.slug.clone(), thread.projects.contains(&project.slug)));
    }

    // gone briefs: kept until dropped here
    for slug in thread
        .projects
        .iter()
        .filter(|slug| !all.iter().any(|project| &project.slug == *slug))
    {
        projs.push((slug.clone(), true));
    }

    Form {
        id: thread.id.clone(),
        title,
        projs,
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
fn access_defaults(thread: &crate::engine::store::Thread) -> crate::domain::sandbox_access::Access {
    let repo = crate::domain::threads::repo_of_thread_store(thread);

    crate::domain::sandbox_access::defaults_in(&crate::infra::config::sandbox(), repo.as_deref())
}

/// The edit form of a thread: title, repo (←→), linked repos and agents (space: on / off).
pub(super) struct Form {
    pub(super) id: String,
    pub(super) title: TextArea,
    /// Repo picks: None = the repo of its dirs (AUTO).
    pub(super) repos: Vec<Option<String>>,
    pub(super) auto: String,
    pub(super) repo_i: usize,
    /// Row 0: auto (the agents assign), then the projects of the repo: (slug, on).
    pub(super) projs: Vec<(String, bool)>,
    pub(super) links: Vec<(String, bool)>,
    pub(super) agents: Vec<(String, bool)>,
    /// The last row: the thread's own sandbox access, the defaults under it (the settings', its
    /// repo's: read at open, 0 file read per frame), its open panel.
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
