use super::{
    Agent, F_HARNESS, F_NAME, F_PROMPT, F_VOICE, FORM_FIELDS, OutStyle, Rect, Sprite, TextArea, agents, sprites,
};

/// New / edit agent form.
pub(super) struct AgentForm {
    pub(super) edit: Option<Agent>,
    pub(super) name: TextArea,
    /// Harness alone (`claude`), harness/model (`codex/gpt-5.5`), an account after `@` (`codex@work/gpt-5.5`).
    pub(super) harness: TextArea,
    /// Claude models: "default" first, then its aliases (+ the agent's own, if not listed).
    pub(super) models: Vec<String>,
    pub(super) model: usize,
    /// Index into `agents::EFFORTS`. Global: ~/.claude/settings.json `effortLevel`.
    pub(super) effort: usize,
    pub(super) voice: TextArea,
    pub(super) prompt: TextArea,
    pub(super) color: usize,
    pub(super) mode: usize,
    /// Index into `styles`; 0 = none.
    pub(super) style: usize,
    pub(super) styles: Vec<(Option<String>, String)>,
    pub(super) sprite: Sprite,
    /// The avatar picker, open over the form (enter on the avatar rows).
    pub(super) picker: Option<crate::features::agents::avatar_picker::Picker>,
    /// The color picker, open over the form (enter on the color row).
    pub(super) color_picker: Option<crate::features::agents::color_picker::ColorPick>,
    pub(super) field: usize,
    pub(super) save: bool,
    pub(super) error: Option<String>,
    pub(super) areas: [Rect; FORM_FIELDS - 1],
    /// `fingerprint` at open: Esc asks before it drops edits.
    pub(super) orig: String,
    /// Harnesses of the harness dropdown: the installed ones (name, label, bin).
    pub(super) harnesses: Vec<(String, String, String)>,
    /// Open dropdown of the harness / model field.
    pub(super) pick: Option<FormPick>,
    /// codehead's MCP servers (settings › mcp servers): name, on for this agent; the cursor.
    pub(super) mcp: Vec<(String, bool)>,
    pub(super) mcp_cur: usize,
    /// The start screen's spaces (`agent_form_space.rs`), the space the agent works in (None: any).
    pub(super) spaces: Vec<crate::domain::spaces::Space>,
    pub(super) space: Option<String>,
}

/// The open dropdown of the agent form: the harness list, or the model list of LOGIN.
#[derive(Clone)]
pub(super) struct FormPick {
    pub(super) model: bool,
    pub(super) login: String,
    pub(super) cursor: usize,
    pub(super) offset: usize,
    pub(super) query: String,
}

impl AgentForm {
    pub(super) fn new(edit: Option<Agent>, styles: &[OutStyle], default_style: Option<&str>) -> AgentForm {
        let profile = agents::parse_profile(edit.as_ref().and_then(|agent| agent.prompt.as_deref()), default_style);
        let styles: Vec<(Option<String>, String)> = std::iter::once((None, "none".into()))
            .chain(styles.iter().map(|style| (Some(style.id.clone()), style.name.clone())))
            .collect();

        // saved, else what the agent tab shows (stable pick), else (new agent) a random regi
        let sprite = profile.sprite.clone().unwrap_or_else(|| match &edit {
            Some(agent) => sprites::default_for(&agent.name),
            None => sprites::random(crate::domain::avatar::Cat::Regi),
        });

        let mut form = AgentForm {
            name: TextArea::new(true, "lowercase name, e.g. nova"),
            harness: TextArea::new(
                true,
                "claude · claude@work · codex/<model> · codex@work · opencode · goose · cursor · pi …",
            ),
            models: std::iter::once("default".to_string())
                .chain(crate::infra::models::claude_aliases())
                .collect(),
            model: 0,
            effort: agents::effort()
                .and_then(|level| agents::EFFORTS.iter().position(|x| *x == level))
                .unwrap_or(0),
            voice: TextArea::new(false, "tone + persona, e.g. dry humour, calls the owner boss"),
            prompt: TextArea::new(false, "standing instructions: role, focus, rules (system prompt)"),
            color: 0,
            mode: 0,
            style: styles.iter().position(|(id, _)| *id == profile.style).unwrap_or(0),
            styles,
            sprite,
            picker: None,
            color_picker: None,
            field: 0,
            save: true,
            error: None,
            areas: [Rect::default(); FORM_FIELDS - 1],
            orig: String::new(),
            harnesses: installed_harnesses(),
            pick: None,
            mcp: Vec::new(),
            mcp_cur: 0,
            spaces: Vec::new(),
            space: edit.as_ref().and_then(|agent| agent.space.clone()),
            edit: None,
        };

        form.harness.set_text("claude");
        form.voice.set_text(&profile.voice);
        form.prompt.set_text(&profile.prompt);

        if let Some(agent) = &edit {
            form.load_agent(agent);
        }

        form.edit = edit;
        form.load_servers();
        form.orig = form.fingerprint();

        form
    }

    fn load_agent(&mut self, agent: &Agent) {
        self.name.set_text(&agent.name);
        self.color = agent.color.as_deref().and_then(agents::color_index).unwrap_or(0);
        self.mode = agents::MODES.iter().position(|name| *name == agent.mode).unwrap_or(0);

        if agent.harness != "claude" {
            self.harness.set_text(&agent.harness_model());
            return;
        }

        self.harness.set_text(&agent.login());

        if let Some(saved) = agent.model.as_deref().filter(|saved| !saved.is_empty()) {
            self.model = self.model_at(saved);
        }
    }

    fn load_servers(&mut self) {
        let own: Vec<String> = self
            .edit
            .as_ref()
            .and_then(|agent| crate::engine::roster::get(&agent.name))
            .map_or_default(|entry| entry.mcp);

        self.mcp = crate::engine::servers::all()
            .into_iter()
            .map(|server| (server.name.clone(), own.contains(&server.name)))
            .collect();
    }

    /// The index of claude model ID; a new one joins the list.
    fn model_at(&mut self, id: &str) -> usize {
        self.models.iter().position(|model| model == id).unwrap_or_else(|| {
            self.models.push(id.to_string());
            self.models.len() - 1
        })
    }

    /// The form's values in 1 string: Esc asks before it drops a form that differs from `orig`.
    pub(super) fn fingerprint(&self) -> String {
        format!(
            "{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{:?}\x1f{:?}",
            self.name.text(),
            self.harness.text(),
            self.model,
            self.effort,
            self.voice.text(),
            self.prompt.text(),
            self.color,
            self.mode,
            self.style,
            self.sprite.id,
            self.mcp,
            self.space
        )
    }

    /// Edits since the form opened.
    pub(super) fn dirty(&self) -> bool {
        self.fingerprint() != self.orig
    }

    pub(super) fn text(&mut self) -> Option<&mut TextArea> {
        match self.field {
            F_NAME => Some(&mut self.name),
            F_HARNESS => Some(&mut self.harness),
            F_VOICE => Some(&mut self.voice),
            F_PROMPT => Some(&mut self.prompt),
            _ => None,
        }
    }

    pub(super) fn multiline(&self) -> bool {
        matches!(self.field, F_VOICE | F_PROMPT)
    }

    /// Harness is claude (or empty = claude), on any account, 0 typed model: the model row applies.
    pub(super) fn is_claude(&self) -> bool {
        !self.harness.text().contains('/') && self.harness_name() == "claude"
    }

    /// The login of the harness field: the part before `/`, `claude` or `claude@work` (empty: claude).
    pub(super) fn login(&self) -> String {
        let text = self.harness.text();
        let login = text.trim().split('/').next().unwrap_or_default().trim();

        if login.is_empty() {
            "claude".into()
        } else {
            login.to_string()
        }
    }

    /// The harness of the harness field: its login without the account.
    pub(super) fn harness_name(&self) -> String {
        crate::engine::accounts::harness_of_key(&self.login()).to_string()
    }

    /// The model: claude → the model row's, else the part after `/` (0: "default").
    pub(super) fn model_id(&self) -> String {
        if self.is_claude() {
            return self.models[self.model].clone();
        }

        let text = self.harness.text();

        text.trim()
            .split_once('/')
            .map(|(_, model)| model.trim().to_string())
            .filter(|model| !model.is_empty())
            .unwrap_or_else(|| "default".into())
    }

    /// LOGIN from the dropdown (`codex`, `claude@work`) into the field. Same harness: its model stays.
    pub(super) fn set_harness(&mut self, login: &str) {
        if login == self.login() {
            return;
        }

        let same = crate::engine::accounts::harness_of_key(login) == self.harness_name();
        let model = self.model_id();

        if same && !self.is_claude() && model != "default" {
            self.harness.load_text(&format!("{login}/{model}"));
            return;
        }

        self.harness.load_text(login);

        if !same {
            self.model = 0;
        }
    }

    /// Model ID of the current harness from the dropdown: claude → the model row, else `login/id`.
    pub(super) fn set_model(&mut self, id: &str) {
        let login = self.login();

        if self.harness_name() == "claude" {
            self.set_claude_model(&login, id);
        } else if id == "default" {
            self.harness.load_text(&login);
        } else {
            self.harness.load_text(&format!("{login}/{id}"));
        }
    }

    fn set_claude_model(&mut self, login: &str, id: &str) {
        self.harness.load_text(login);
        self.model = self.model_at(id);
    }

    /// `claude`, `claude@work/opus`, or the harness text as typed (other harnesses).
    pub(super) fn harness_model(&self) -> String {
        let text = self.harness.text().trim().to_string();

        if !self.is_claude() {
            return text;
        }

        match self.models[self.model].as_str() {
            "default" => self.login(),
            model => format!("{}/{model}", self.login()),
        }
    }

    /// None: effortLevel unset.
    pub(super) fn effort_level(&self) -> Option<&'static str> {
        Some(agents::EFFORTS[self.effort]).filter(|level| *level != "default")
    }

    /// r: a random avatar of the category, the speed and eyes kept.
    pub(super) fn random_sprite(&mut self) {
        let current = self.sprite.avatar;
        let random = sprites::random(current.cat).avatar;

        self.sprite = Sprite::of(crate::domain::avatar::Avatar {
            idx: random.idx,
            ..current
        });
    }

    pub(super) fn profile(&self) -> agents::Profile {
        agents::Profile {
            style: self.styles[self.style].0.clone(),
            voice: self.voice.text().trim().to_string(),
            prompt: self.prompt.text().trim().to_string(),
            sprite: Some(self.sprite.clone()),
        }
    }

    pub(super) fn spec(&self, styles: &[OutStyle], global: Option<&str>) -> agents::Spec {
        let harness = self.harness_model();

        agents::Spec {
            name: self.name.text().trim().to_string(),
            prompt: agents::compose(
                &self.profile(),
                styles,
                if harness.is_empty() { "claude" } else { &harness },
                global,
            ),
            harness,
            color: Some(agents::COLORS[self.color].to_string()),
            mode: agents::MODES[self.mode].to_string(),
            mcp: self
                .mcp
                .iter()
                .filter(|(_, on)| *on)
                .map(|(server, _)| server.clone())
                .collect(),
            space: self.space.clone(),
        }
    }

    /// The agent as the form holds it: the profile sidebar shows it live.
    pub(super) fn agent(&self, styles: &[OutStyle], global: Option<&str>) -> Agent {
        let spec = self.spec(styles, global);
        let choice = agents::split_harness(&spec.harness);
        let saved = self.edit.clone().unwrap_or_default();

        Agent {
            name: spec.name,
            harness: choice.harness,
            account: choice.account,
            model: choice.model,
            color: spec.color,
            mode: spec.mode,
            prompt: Some(spec.prompt),
            space: spec.space,
            ..saved
        }
    }

    /// What the base style does for this harness.
    pub(super) fn style_note(&self, global: Option<&str>) -> String {
        let claude = self.harness_name() == "claude";
        let (id, name) = &self.styles[self.style];

        match (id, claude, global) {
            (None, true, Some(global_style)) => {
                format!("claude agents still get {global_style} from ~/.claude/settings.json")
            }
            (None, _, _) => "no base style".into(),
            (Some(_), true, Some(global_style)) if global_style == name => {
                "= global outputStyle: claude applies it, 0 copies in the prompt".to_string()
            }
            (Some(_), _, _) => format!("{name} goes into the agent prompt"),
        }
    }
}

/// The installed harnesses: name, label, bin.
fn installed_harnesses() -> Vec<(String, String, String)> {
    crate::engine::harnesses::installed()
        .into_iter()
        .map(|harness| {
            (
                harness.name.to_string(),
                harness.label.to_string(),
                harness.bin.to_string(),
            )
        })
        .collect()
}
