//! Screens: code (the editor, the start) | new (compose) | merge | settings (agents, sequences) | agent form (new / edit); notes = sub-screen of task. Modals: quick (alt+m), y/n confirm, info.

pub(crate) mod start;

pub(crate) mod repo_pick;

use crate::domain::drafts;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::domain::agents::{self, Agent, Use};
use crate::domain::drafts::Draft;
use crate::domain::notes::{Notes, Row, slug};
use crate::domain::threads::{self, Worktree};
use crate::features::prompt_input::attach::{Pasted, Paster};
use crate::features::prompt_input::command::Command;
use crate::infra::background::{self, Reads};
use crate::infra::claude::{self, Session};
use crate::infra::styles::{self, Style as OutStyle};
use crate::ui::dropdown;
use crate::ui::mention::Mention;
use crate::ui::preview::Previews;
use crate::ui::sprites::{self, Sprite};
use crate::ui::textarea::{Outcome as Input, TextArea};
use crate::ui::theme;

/// Agent card rows: the sprite + 2 border rows.
use crate::ui::cards::CARD_H;

/// Below this width the preview goes under the list (1/3 list, 2/3 preview).
const THIN: u16 = 110;

/// The main tabs in order (F1-F4, alt+1-4). Agents, sequences: sub-tabs of the settings.
const MAIN_TABS: [Tab; 4] = [Tab::Code, Tab::New, Tab::Merge, Tab::Settings];

/// Choices of REPO (CWD: the dir codehead runs in): current branch, new branch, new branch +
/// worktree, default branch (main, else master), the other branches (newest commit first).
fn where_choices(repo: &Path, cwd: &Path) -> Choices {
    // 2 git runs at once (~15 ms each): off the UI thread (`quick_choices` until then)
    let (branches, checkouts) = std::thread::scope(|scope| {
        let checkouts = scope.spawn(|| threads::checkouts(repo));

        (threads::branches(repo), checkouts.join().unwrap_or_default())
    });

    choices_of(repo, cwd, branches, checkouts)
}

/// The where choices by the file system only (0 git runs): current branch, new branch, new
/// branch + worktree. The branches come with `where_choices`.
fn quick_choices(repo: &Path, cwd: &Path) -> Choices {
    choices_of(repo, cwd, Vec::new(), HashMap::new())
}

fn choices_of(repo: &Path, cwd: &Path, branches: Vec<String>, checkouts: HashMap<String, String>) -> Choices {
    let here_branch = threads::current_branch(cwd);
    let repo_branch = threads::current_branch(repo);
    let here_dir = threads::toplevel(cwd)
        .unwrap_or_else(|| repo.to_path_buf())
        .display()
        .to_string();
    let default = ["main", "master"]
        .into_iter()
        .find(|name| branches.iter().any(|branch| branch == name))
        .map(String::from);
    let mut wheres = vec![Where::Current, Where::NewBranch, Where::NewWorktree];

    if let Some(main) = default.as_ref().filter(|main| **main != here_branch) {
        wheres.push(Where::Branch(main.clone()));
    }

    wheres.extend(
        branches
            .into_iter()
            .filter(|branch| *branch != here_branch && Some(branch) != default.as_ref())
            .map(Where::Branch),
    );

    Choices {
        wheres,
        checkouts,
        repo_branch,
        here_branch,
        here_dir,
    }
}

const F_NAME: usize = 0;
/// The space the agent works in (1+ space): ←→ pick.
const F_SPACE: usize = 1;
const F_HARNESS: usize = 2;
/// The subscription of the harness in the agent's space (2+ there): ←→ pick.
const F_SUBSCRIPTION: usize = 3;
const F_MODEL: usize = 4;
const F_EFFORT: usize = 5;
const F_COLOR: usize = 6;
const F_MODE: usize = 7;
const F_STYLE: usize = 8;
const F_MCP: usize = 9;
const F_SET: usize = 10;
const F_SPRITE: usize = 11;
const F_VOICE: usize = 12;
const F_PROMPT: usize = 13;
const F_BUTTONS: usize = 14;
const FORM_FIELDS: usize = 15;

/// The roster, the effort, the usage, the spaces (tests: None).
type AgentSnapshot = (
    Vec<Agent>,
    String,
    HashMap<String, Vec<Use>>,
    Option<Vec<crate::domain::spaces::Space>>,
);

/// 2 esc presses within this time: quit on the task tab, close local controls elsewhere.
const DOUBLE_ESC: Duration = Duration::from_millis(500);

/// Toast tail for a session restart after an agent edit.
fn restart_note(result: &agents::Restart) -> String {
    let mut parts = Vec::new();

    if result.resumed > 0 {
        parts.push(format!(
            "{} restarted (conversation kept)",
            crate::domain::naming::counted(result.resumed, "session")
        ));
    }

    if result.stopped > 0 {
        parts.push(format!(
            "{} stopped (new harness: next message starts fresh)",
            crate::domain::naming::counted(result.stopped, "session")
        ));
    }

    if !result.busy.is_empty() {
        parts.push(format!(
            "{} busy: old profile until stopped ({})",
            result.busy.len(),
            result.busy.join(", ")
        ));
    }

    if !result.failed.is_empty() {
        parts.push(format!("failed: {}", result.failed.join("; ")));
    }

    parts.iter().fold(String::new(), |mut output, part| {
        output.push_str(" · ");
        output.push_str(part);
        output
    })
}

/// Area of the (rows, index) row at AT.
fn find_rows(rows: &[(Rect, usize)], at: Position) -> Option<Rect> {
    rows.iter().map(|(rect, _)| *rect).find(|rect| rect.contains(at))
}

/// The row of a thread card (the menu opens it as the threads popup does).
fn worktree_of(card: &crate::ui::thread_card::Card) -> Worktree {
    let path = card.dir.as_ref().map_or_default(|dir| dir.display().to_string());
    let thread = crate::domain::threads::Thread {
        id: card.id.clone(),
        title: card.title.clone(),
        state: card.state.clone(),
        live: card.agents.live,
        updated: card.activity / 1000,
        worktree: None,
        branch: (!card.branch.is_empty()).then(|| card.branch.clone()),
        dir: Some(path.clone()),
        busy: card.agents.busy,
        needs: card.agents.blocked.then(|| "question".to_string()),
        ..Default::default()
    };

    Worktree {
        path,
        branch: if card.branch.is_empty() {
            "in place".into()
        } else {
            card.branch.clone()
        },
        thread: Some(thread),
        unpushed: 0,
        when: String::new(),
        linked: card.worktree,
        repo: card.repo.clone(),
    }
}

/// HINTS as a key hint line: `key: label · key: label`.
fn hint_line(hints: &[(&str, &str)]) -> String {
    let items: Vec<String> = hints.iter().map(|(key, label)| format!("{key}: {label}")).collect();

    items.join(" · ")
}

fn trash(path: &std::path::Path) -> Result<&'static str, String> {
    let ok = |command: &mut std::process::Command| {
        command
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if ok(std::process::Command::new("gio").arg("trash").arg(path)) {
        return Ok("moved to trash");
    }

    if ok(std::process::Command::new("trash-put").arg(path)) {
        return Ok("moved to trash");
    }

    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };

    result.map(|()| "deleted").map_err(|error| error.to_string())
}

/// App name pill at the left of the header and the waiting screen.
const BRAND: &str = " codehead ";

/// Waiting screen while a thread starts.
pub(crate) fn draw_status(frame: &mut Frame, text: &str, tick: usize) {
    let area = frame.area();

    frame.render_widget(Paragraph::new("").style(theme::text()), area);
    let spin = ["◐", "◓", "◑", "◒"][tick % 4];
    let line = Line::from(vec![
        Span::styled(BRAND, theme::accent_bold()),
        Span::styled(format!(" {spin} "), theme::accent()),
        Span::styled(text.to_string(), theme::muted()),
    ]);

    frame.render_widget(Paragraph::new(line), Rect { height: 1, ..area });
    theme::backdrop(frame.buffer_mut());
}

/// The sequence a new task of repo KEY starts with: the last one picked there.
fn sequence_defaults_path() -> PathBuf {
    crate::engine::data_dir().join("flow-defaults.json")
}

fn sequence_default_get(key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(sequence_defaults_path()).ok()?).ok()?;

    value[key].as_str().map(String::from)
}

fn sequence_default_set(key: &str, slug: &str) {
    let path = sequence_defaults_path();
    let mut value: serde_json::Value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    value[key] = serde_json::Value::String(slug.to_string());
    let _ = crate::engine::write_atomic(&path, value.to_string().as_bytes());
}

mod account_sign_in;
mod actions;
mod agent_form;
mod agent_form_space;
mod agent_navigation;
mod agents_draw;
mod agents_space;
mod app_state;
mod code_form;
mod code_form_draw;
mod code_tab;
mod code_unsaved;
mod commands;
mod compose_draw;
mod compose_files;
mod compose_input;
mod drafts_menu;
mod draw;
mod form_draw;
mod form_models;
mod initialize;
mod input;
mod issue_menu;
mod list_input;
mod modal_draw;
mod modal_input;
mod mouse;
mod navigation;
mod notes_draw;
mod paste;
mod refresh;
mod repository;
mod selection;
mod sequence_switch;
mod settings_sequences;
mod state_initialization;
mod tabs;
mod task_access;
mod task_context;
mod task_drafts;
mod task_message;
mod task_sequences;
mod task_sidebar;
mod task_sidebar_draw;
mod task_space;
mod threads_draw;
mod threads_popup;
mod where_menu;

use agent_form::{AgentForm, FormPick};
pub(crate) use app_state::App;

#[cfg(test)]
#[path = "start_screen_tests.rs"]
mod start_screen_tests;

#[cfg(test)]
pub(crate) use agent_form_space::tests::agent_form_on_login;
#[cfg(test)]
pub(crate) use agents_space::tests::{agents_on_any_space, agents_on_space_card, threads_on_space_row};
#[cfg(test)]
pub(crate) use task_space::tests::new_thread_of_0_space;

#[cfg(test)]
#[path = "start_screen_navigation_keys_tests.rs"]
mod navigation_keys;

#[cfg(test)]
#[path = "start_screen_preview_selection_tests.rs"]
mod preview_selection_tests;

#[cfg(test)]
#[path = "start_screen_sequence_menu_tests.rs"]
mod sequence_menu_tests;

#[cfg(test)]
#[path = "start_screen_sequence_switch_tests.rs"]
mod sequence_switch_tests;

#[cfg(test)]
#[path = "start_screen_keys_tests.rs"]
mod key_fix_tests;

mod controls;
use controls::{
    Act, Choices, Cmd, ConfirmAction, Field, Job, Modal, Region, Regions, Screen, SequenceMenu, StartCtx, Tab, Where,
    WhereMenu,
};
pub(crate) use controls::{Config, Outcome, Suspend, Target};

mod task_layout;
mod task_start;

mod sequence_preview;

mod form_input;

mod preview_selection;

use preview_selection::draw_preview_selection;

mod header_draw;

mod screen_layout;

mod preview_draw;

use preview_draw::draw_preview;

mod filter_draw;

use filter_draw::{draw_agent_filter, draw_note_filter};

mod mouse_lists;

use mouse_lists::mouse_lists;

mod mouse_compose;

use mouse_compose::mouse_compose;

mod mouse_form;

use mouse_form::mouse_agent_form;

#[cfg(test)]
mod start_screen_mouse_tests;

pub(crate) use crate::domain::matcher::fuzzy;
pub(crate) use crate::infra::paths::tilde;
pub(crate) use crate::ui::keys::key_name;
