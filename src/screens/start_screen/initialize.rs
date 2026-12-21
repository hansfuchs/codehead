use super::app_state::{
    AgentListState, App, ComposeState, DraftSelectionState, ModelCatalogState, NoteListState, OverlaysState,
    PreviewState, RepositoryState, SequenceSelectionState, ThreadListState,
};
use super::{Config, PathBuf, Reads, Rect, Tab, drafts, where_choices};

impl App {
    pub(crate) fn new(cfg: Config, title: &str) -> App {
        let (agent_list, synced) = AgentListState::load();
        let mut app = App {
            warmed: false,
            merge_tab: crate::screens::merge::merge_tab::MergeTab::default(),
            sequences_tab: crate::features::sequences::SequencesTab::new(Some(cfg.cwd.clone())),
            sub_area: Rect::default(),
            merge_area: Rect::default(),
            code_tab: super::code_tab::CodeTab::new(&cfg.cwd),
            code_form: super::code_form::CodeForm::default(),
            unsaved: super::code_unsaved::Unsaved::default(),
            tab: if cfg.copy_mode { Tab::Notes } else { Tab::New },
            settings: None,
            tabs_focus: false,
            jobs: Reads::default(),
            job_n: 0,
            settings_path: settings_path(),
            home: crate::infra::config::home(),
            outcome: None,
            suspend: None,
            settings_typed: false,
            compose: ComposeState::load(&cfg, title, &agent_list.agents),
            note_list: NoteListState::load(&cfg),
            agent_list,
            thread_list: ThreadListState::new(&cfg),
            repository: RepositoryState::load(&cfg),
            sequence_selection: SequenceSelectionState::new(),
            issues: super::issue_menu::IssueState::default(),
            task_access: super::app_state::TaskAccessState::default(),
            task_space: super::task_space::TaskSpace::load(cfg.spaces.as_deref()),
            model_catalog: ModelCatalogState::new(),
            draft_selection: DraftSelectionState::new(),
            overlays: OverlaysState::new(),
            preview: PreviewState::new(),
            cfg,
        };

        finish_setup(&mut app, &synced);
        app
    }

    /// Style for new agents: the global outputStyle, else mecha, else none.
    pub(super) fn default_style(&self) -> Option<String> {
        let global = self.agent_list.global_style.as_deref();

        self.agent_list
            .styles
            .iter()
            .find(|style| Some(style.name.as_str()) == global)
            .or_else(|| self.agent_list.styles.iter().find(|style| style.id == "mecha"))
            .map(|style| style.id.clone())
    }
}

fn settings_path() -> PathBuf {
    // temp dir: tests only
    if cfg!(test) {
        std::env::temp_dir().join(format!(
            "codehead-settings-app-{}-{:?}.toml",
            std::process::id(),
            std::thread::current().id()
        ))
    } else {
        crate::infra::config::path()
    }
}

fn finish_setup(app: &mut App, synced: &[String]) {
    app.rebuild();
    app.draft_selection.draft_saved = app.draft().content();
    app.draft_selection.drafts = drafts::load(&app.cfg.drafts, &app.draft_selection.draft_id);

    if !synced.is_empty() {
        app.toast(
            format!("prompts synced with output-styles: {}", synced.join(", ")),
            false,
        );
    }

    app.refresh_threads();
    app.refresh_agents();

    if cfg!(test) {
        return;
    }

    app.reload_notes();

    if let Some(repo) = app.cfg.repo.clone() {
        let cwd = app.cfg.cwd.clone();

        app.repository
            .where_reads
            .request(repo.clone(), move || where_choices(&repo, &cwd));
    }
}
