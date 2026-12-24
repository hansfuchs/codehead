//! Settings › mcp servers: codehead's own servers (`mcp.toml`) and those each harness has, grouped by source.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::sync::mpsc::Receiver;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

use crate::engine::harnesses;
use crate::engine::roster::{self, Agent};
use crate::engine::servers::{self, Server, Status};
use crate::infra::mcp_list::{self, Native};
use crate::ui::textarea::TextArea;
use crate::ui::theme;

/// What a row is.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Codehead(String),
    Native { harness: String, name: String },
}

#[derive(Clone, Debug)]
struct Item {
    key: Key,
    group: &'static str,
    name: String,
    /// connected, needs-auth, failed, pending, off, unknown
    state: String,
    detail: String,
    /// Why it needs action ("": 0 action).
    action: String,
}

/// Background results.
enum Msg {
    Refreshed(mcp_list::Found),
    Probed,
    /// An import of a harness's server ended: (harness, name, the server + its toast).
    Imported {
        harness: String,
        name: String,
        result: Result<(Server, String), String>,
    },
    /// The save of this edit form ended: (the server, every server).
    Saved(Box<EditForm>, Result<(Server, Vec<Server>), String>),
}

/// The add / edit form of a codehead server.
struct EditForm {
    /// The server before the edit (None: a new server).
    old: Option<Server>,
    kind: usize,
    name: TextArea,
    target: TextArea,
    secrets: TextArea,
    auto_allow: bool,
    field: usize,
}

/// `oauth`: type http, codehead holds its OAuth sign-in (`Server::oauth`).
const KINDS: [&str; 4] = ["stdio", "http", "sse", "oauth"];

/// The index of `oauth` in `KINDS`.
const OAUTH: usize = 3;

/// The agents picker: which agents get server NAME, by harness.
struct Pick {
    name: String,
    rows: Vec<(Agent, bool)>,
    cursor: usize,
}

enum Modal {
    Info {
        title: String,
        lines: Vec<String>,
        login: Option<(String, String)>,
        /// codehead's server `e` opens in the edit form.
        edit: Option<String>,
    },
    Edit(Box<EditForm>),
    Agents(Pick),
    Confirm {
        text: String,
        then: Then,
    },
}

enum Then {
    Delete(String),
    Import {
        harness: String,
        name: String,
        source: String,
        /// The URL or command line the harness lists.
        target: String,
    },
}

struct McpJobs {
    tx: crate::infra::bus::Tx<Msg>,
    rx: Receiver<Msg>,
    /// Jobs running: CLI refresh, probe, import, save.
    refreshing: bool,
    probing: bool,
    busy: Vec<String>,
    cli_errors: Vec<(String, String)>,
}

pub(crate) struct McpTab {
    filter: TextArea,
    filtering: bool,
    cursor: usize,
    offset: usize,
    servers: Vec<Server>,
    natives: Vec<Native>,
    statuses: BTreeMap<String, BTreeMap<String, Status>>,
    agents: Vec<Agent>,
    /// claude.ai connectors Claude Code ever connected (`claudeAiMcpEverConnected`).
    ever: std::collections::HashSet<String>,
    jobs: McpJobs,
    status: String,
    error: bool,
    modal: Option<Modal>,
    /// Click targets of the last draw: (area, index into `items()`).
    hits: Vec<(Rect, usize)>,
    modal_hits: Vec<(Rect, usize)>,
    /// The last esc in the edit form: a 2nd within 2 s drops its edits.
    esc_at: Option<std::time::Instant>,
    /// The edit form whose save failed while another modal was open: back when that one closes.
    failed: Option<Box<EditForm>>,
    /// A sign-in the screen runs in the plain terminal (its CLI needs one).
    login: Option<Login>,
    /// The server signed in to last. True: a refresh from before the sign-in still runs, its result is old.
    checking: Option<(String, bool)>,
}

impl McpTab {
    pub(crate) fn new() -> Self {
        let (sender, receiver) = crate::infra::bus::channel();
        let filter = TextArea::new(true, "");
        let mut tab = Self {
            filter,
            filtering: false,
            cursor: 0,
            offset: 0,
            servers: Vec::new(),
            natives: Vec::new(),
            statuses: BTreeMap::new(),
            agents: Vec::new(),
            ever: HashSet::default(),
            jobs: crate::features::settings::mcp_tab::McpJobs {
                tx: sender,
                rx: receiver,
                refreshing: false,
                probing: false,
                busy: Vec::new(),
                cli_errors: Vec::new(),
            },

            status: String::new(),
            error: false,
            modal: None,
            hits: Vec::new(),
            modal_hits: Vec::new(),
            esc_at: None,
            failed: None,
            login: None,
            checking: None,
        };

        tab.load();

        tab
    }

    /// codehead's servers, the cached statuses, the agents: from disk.
    fn load(&mut self) {
        load_mcp_tab(self);
    }

    /// The tab came into view: refresh the harness lists and probe codehead's servers.
    pub(crate) fn enter(&mut self) {
        self.load();

        if cfg!(test) {
            return;
        }

        start_refresh(self);

        self::probe(self);
    }

    /// An esc closes a form, a menu or the filter here.
    pub(crate) fn holds_esc(&self) -> bool {
        self.modal.is_some() || self.filtering
    }

    /// Jobs still running: the draw shows "updating".
    pub(crate) fn updating(&self) -> bool {
        self.jobs.refreshing || self.jobs.probing || !self.jobs.busy.is_empty()
    }

    /// Every row the filter keeps: the "needs action" rows first, then all rows by group.
    fn items(&self) -> (Vec<Item>, usize) {
        items_mcp_tab(self)
    }

    fn current(&self) -> Option<Item> {
        self.items().0.get(self.cursor).cloned()
    }

    fn login(&mut self, harness: &str, name: String) {
        login_mcp_tab(self, harness, name);
    }

    fn run(&mut self, then: Then) {
        run_mcp_tab(self, then);
    }

    pub(crate) fn paste(&mut self, text: &str) {
        match &mut self.modal {
            Some(Modal::Edit(form)) => match form.field {
                0 => form.name.insert(&text.replace(['\n', '\r'], "")),
                2 => form.target.insert(&text.replace(['\n', '\r'], " ")),
                3 => form.secrets.insert(text),
                _ => {}
            },
            None if self.filtering => self.filter.insert(&text.replace(['\n', '\r'], "")),
            _ => {}
        }
    }

    pub(crate) fn help(&self) -> &'static [(&'static str, &'static str)] {
        help_mcp_tab(self)
    }
}

/// The keychain entries of the deleted SERVER gone, off the UI thread (tens of ms each).
fn forget_keys(server: Server) {
    let mut refs = server.secrets();

    refs.retain(|value| value.starts_with("keychain:"));

    if refs.is_empty() && !server.oauth {
        return;
    }

    std::thread::spawn(move || {
        for reference in &refs {
            servers::forget_secret(reference);
        }

        if server.oauth {
            crate::engine::mcp_bridge::sign_out(&server.name);
        }
    });
}

impl Default for McpTab {
    fn default() -> Self {
        Self::new()
    }
}

/// The group of connectors Claude Code never connected (its "unused connectors").
const UNUSED: &str = "claude.ai connectors · unused";

impl EditForm {
    fn target_hint(kind: usize) -> &'static str {
        if kind == 0 {
            "npx -y @modelcontextprotocol/server-filesystem ~/x"
        } else {
            "https://mcp.example.com/mcp"
        }
    }

    fn set_kind(&mut self, kind: usize) {
        self.kind = kind;
        self.target.placeholder = Self::target_hint(kind).into();
    }

    fn edited(&self) -> bool {
        let kind = self.old.as_ref().map_or(0, kind_index);
        let auto_allow = self.old.as_ref().is_none_or(|server| server.auto_allow);

        self.name.edited()
            || self.target.edited()
            || self.secrets.edited()
            || (self.kind, self.auto_allow) != (kind, auto_allow)
    }

    fn of(server: Option<&Server>) -> EditForm {
        let input = |text: &str, hint: &str, single: bool| {
            let mut textarea = TextArea::new(single, hint);

            textarea.set_text(text);
            textarea.style = Some(theme::text());
            textarea
        };

        let kind = server.map_or(0, kind_index);

        let target = server.map_or_default(Server::target);

        let pairs = server.map(server_secrets).map_or_default(|secrets| {
            secrets
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("\n")
        });

        EditForm {
            old: server.cloned(),
            kind,
            name: input(server.map_or("", |server| server.name.as_str()), "linear", true),
            target: input(&target, Self::target_hint(kind), true),
            secrets: input(&pairs, "API_KEY=…", false),
            auto_allow: server.is_none_or(|server| server.auto_allow),
            field: 0,
        }
    }
}

/// The `KINDS` index of SERVER: `oauth` for an http server with codehead's sign-in.
fn kind_index(server: &Server) -> usize {
    if server.oauth {
        return OAUTH;
    }

    KINDS.iter().position(|key| *key == server.kind).unwrap_or(0)
}

fn server_secrets(server: &Server) -> &BTreeMap<String, String> {
    if server.kind == "stdio" {
        &server.env
    } else {
        &server.headers
    }
}

#[cfg(test)]
#[path = "settings_mcp_tab_tests.rs"]
mod tests;

mod draw;
mod draw_helpers;
mod key;
mod key_helpers;
mod mouse;
mod poll;

mod catalog;
use catalog::{codehead_item, ever_connected, harness_label, harness_order, icon, info_for, native_item};

mod edit;
use edit::{import, save_edit, secrets_at_end, secrets_at_start};

mod login;
pub(crate) use login::Login;
use login::{login_mcp_tab, report_checked};

mod actions;
use actions::{
    agents_current, import_current, imported, login_current, open_add, open_agents, open_current, probe, save_agents,
    say, toggle_allow,
};

fn row(frame: &mut Frame, area: Rect, item: &Item, detail: &str, selected: bool, label_width: usize) {
    let (mark, icon_style) = icon(&item.state);
    let base = if selected { theme::pill() } else { theme::text() };

    let name: String = if item.name.chars().count() > label_width {
        item.name.chars().take(label_width - 1).chain(['…']).collect()
    } else {
        item.name.clone()
    };

    let pad = label_width.saturating_sub(name.chars().count());
    let room = (area.width as usize).saturating_sub(label_width + 5);
    let detail: String = detail.chars().take(room).collect();
    let line = Line::from(vec![
        Span::styled(format!(" {mark} "), if selected { base } else { icon_style }),
        Span::styled(format!("{name}{} ", " ".repeat(pad)), base),
        Span::styled(detail, if selected { base } else { theme::muted() }),
    ]);

    frame.render_widget(Paragraph::new(line).style(base), area);
}

#[cfg(test)]
use catalog::read_ever;
#[cfg(test)]
use edit::{secure, server};

fn load_mcp_tab(mcp_tab: &mut McpTab) {
    match servers::load() {
        Ok(value) => mcp_tab.servers = value,
        Err(error) => self::say(error, true, mcp_tab),
    }

    mcp_tab.statuses = servers::statuses();
    mcp_tab.agents = roster::active();
    mcp_tab.ever = ever_connected();

    // the cache: natives as the last refresh left them
    if mcp_tab.natives.is_empty() {
        mcp_tab.natives = mcp_tab
            .statuses
            .iter()
            .filter(|(harness, _)| *harness != "codehead")
            .flat_map(|(harness, statuses)| {
                statuses
                    .iter()
                    .filter(|(_, status)| status.source != "codehead" && !status.source.is_empty())
                    .map(move |(name, status)| Native {
                        harness: harness.clone(),
                        name: name.clone(),
                        source: status.source.clone(),
                        target: String::new(),
                        status: status.clone(),
                    })
            })
            .collect();
    }
}

fn items_mcp_tab(mcp_tab: &McpTab) -> (Vec<Item>, usize) {
    let query = mcp_tab.filter.text().trim().to_lowercase();

    let keep = |item: &Item| {
        query.is_empty()
            || crate::domain::matcher::fuzzy(&query, &item.name).is_some()
            || crate::domain::matcher::fuzzy(&query, item.group).is_some()
    };

    let mut all: Vec<Item> = mcp_tab
        .servers
        .iter()
        .map(|server| codehead_item(server, mcp_tab))
        .collect();
    let order = [
        "Claude Code · own config",
        "claude.ai connectors · Claude Code only",
        "Claude Code plugins · Claude Code only",
        "Codex · own config",
        "OpenCode · own config",
        UNUSED,
    ];
    let mut natives: Vec<Item> = mcp_tab
        .natives
        .iter()
        .map(|native| native_item(native, mcp_tab))
        .collect();

    natives.sort_by_key(|item| {
        (
            order.iter().position(|group| *group == item.group).unwrap_or(9),
            item.name.to_lowercase(),
        )
    });

    all.extend(natives);
    let all: Vec<Item> = all.into_iter().filter(|item| keep(item)).collect();

    let mut out: Vec<Item> = all
        .iter()
        .filter(|item| !item.action.is_empty())
        .cloned()
        .map(|mut item| {
            item.group = "needs action";
            item
        })
        .collect();

    let action_count = out.len();

    out.extend(all);

    (out, action_count)
}

fn run_mcp_tab(mcp_tab: &mut McpTab, then: Then) {
    match then {
        Then::Delete(name) => {
            let mut deleted = None;

            let saved = servers::change(|all| {
                deleted = all.iter().find(|server| server.name == name).cloned();
                all.retain(|server| server.name != name);
                Ok(())
            });

            let all = match saved {
                Ok(all) => all,
                Err(error) => return self::say(error, true, mcp_tab),
            };

            if let Some(server) = deleted {
                forget_keys(server);
            }

            for mut agent in roster::active().into_iter().filter(|agent| agent.mcp.contains(&name)) {
                agent.mcp.retain(|listed| *listed != name);
                let _ = roster::save(&agent);
            }

            mcp_tab.servers = all;
            mcp_tab.agents = roster::active();
            self::say(format!("{name}: deleted"), false, mcp_tab);
        }
        // the harness CLI and the keychain take seconds: off the UI thread (tests: at once)
        Then::Import {
            harness,
            name,
            source,
            target,
        } => {
            let (job_harness, job_name) = (harness.clone(), name.clone());
            let run = move || import(&job_harness, &job_name, (&source, &target));

            if cfg!(test) {
                let result = run();

                return self::imported(&harness, &name, result, mcp_tab);
            }

            mcp_tab.jobs.busy.push(name.clone());
            self::say(format!("importing {name}…"), false, mcp_tab);
            let sender = mcp_tab.jobs.tx.clone();

            std::thread::spawn(move || {
                let _ = sender.send(Msg::Imported {
                    harness,
                    name,
                    result: run(),
                });
            });
        }
    }
}

fn help_mcp_tab(mcp_tab: &McpTab) -> &'static [(&'static str, &'static str)] {
    match &mcp_tab.modal {
        Some(Modal::Edit(_)) => &[
            ("↑↓", "field"),
            ("←→", "type"),
            ("space", "auto-allow"),
            ("ctrl+s", "save"),
            ("esc", "cancel"),
        ],
        Some(Modal::Agents(_)) => &[
            ("↑↓", "move"),
            ("space", "agent"),
            ("h", "whole harness"),
            ("enter", "save"),
            ("esc", "cancel"),
        ],
        Some(Modal::Confirm { .. }) => &[("y enter", "yes"), ("n esc", "no")],
        Some(Modal::Info { .. }) => &[("l", "sign in"), ("e", "edit"), ("enter esc", "close")],
        None if mcp_tab.filtering => &[("type", "search"), ("enter ↓", "list"), ("esc", "clear")],
        None => &[
            ("ctrl+f", "search"),
            ("a", "add"),
            ("enter", "edit / details"),
            ("g", "agents"),
            ("l", "sign in"),
            ("i", "import"),
            ("t", "auto-allow"),
            ("d", "delete"),
            ("r", "refresh"),
        ],
    }
}

fn start_refresh(mcp_tab: &mut McpTab) {
    if !mcp_tab.jobs.refreshing {
        mcp_tab.jobs.refreshing = true;
        let sender = mcp_tab.jobs.tx.clone();

        std::thread::spawn(move || {
            let _ = sender.send(Msg::Refreshed(mcp_list::refresh()));
        });
    }
}
