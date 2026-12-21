//! Helix in codehead's look: a theme made from the palette in use and the changes view's syntax
//! colors, and the owner's Helix config with that theme and codehead's own keys (`private_keys`). Both lie in the data dir (agents cannot
//! write there); 0 file of the owner's Helix is touched.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::editors::{Editor, Open};
use crate::ui::theme::{Palette, hex, pal, tint};

/// Helix's scopes of code → the scope of the changes view's highlighter that colors the same
/// text. The 2 parsers cut code differently: each pair is the one whose colors match the changes
/// view in the most characters, over samples in 14 languages and every syntax theme. Helix falls
/// back from `a.b.c` to `a.b`; `source` is plain text (a scope without a color would let the
/// string or comment around it through).
const SYNTAX: [(&str, &str); 48] = [
    ("attribute", "entity.other.attribute-name"),
    ("comment", "comment"),
    ("constant", "source"),
    ("constant.builtin", "constant"),
    ("constant.character", "string"),
    ("constant.character.escape", "constant.character.escape"),
    ("constant.numeric", "constant"),
    ("constructor", "source"),
    ("function", "support.function.any-method"),
    ("function.builtin", "support.function"),
    ("function.call", "variable.function"),
    ("function.macro", "source"),
    ("keyword", "keyword"),
    ("keyword.function", "storage.type.function"),
    ("keyword.operator", "keyword.operator"),
    ("keyword.storage.modifier.ref", "keyword.operator"),
    ("label", "string"),
    ("markup.bold", "markup.bold"),
    ("markup.heading", "entity.name.section"),
    ("markup.heading.marker", "markup.heading punctuation.definition.heading"),
    ("markup.italic", "source"),
    (
        "markup.link.label",
        "meta.link.reference punctuation.definition.constant",
    ),
    ("markup.link.text", "meta.link"),
    ("markup.link.url", "comment"),
    ("markup.list", "markup.list punctuation.definition.list_item"),
    ("markup.quote", "markup.quote"),
    ("markup.raw", "entity.name"),
    ("namespace", "source"),
    ("none", "source"),
    ("operator", "keyword.operator"),
    ("punctuation", "source"),
    ("punctuation.special", "keyword.operator"),
    ("string", "string"),
    ("string.regexp", "source"),
    ("string.special", "constant.other.color"),
    ("string.special.path", "string"),
    ("string.special.symbol", "constant"),
    ("string.special.url", "string"),
    ("tabstop", "comment"),
    ("tag", "entity.name.tag"),
    ("type", "source"),
    ("type.builtin", "entity.name.type"),
    ("type.enum.variant.builtin", "entity.name.type"),
    ("type.parameter", "entity.name.type"),
    ("ui.text", "source"),
    ("variable", "source"),
    ("variable.builtin", "variable.language"),
    ("variable.other.member", "variable"),
];

/// What a running Helix wears.
#[derive(Debug, PartialEq)]
pub(super) struct Worn {
    /// None: the theme the owner's config names.
    pub palette: Option<Palette>,
    /// The owner's Helix config, the base of codehead's copy.
    pub owner: PathBuf,
}

/// EDITOR, Helix dressed in the palette in use over the config OWNER; what it wears. None: another
/// editor, or OWNER is broken (Helix says why).
pub(super) fn dress(mut editor: Editor, owner: PathBuf) -> (Editor, Option<Worn>) {
    if editor.open != Open::Typed {
        return (editor, None);
    }

    let mut worn = Worn {
        palette: Some(pal()),
        owner,
    };
    if !worn.write() {
        return (editor, None);
    }

    let config = dir().join("config.toml").display().to_string();

    editor.argv.extend(["-c".to_string(), config]);

    (editor, Some(worn))
}

impl Worn {
    /// The theme of the palette and the config that names it; false: Helix starts as the owner set it up.
    // shortcut: 1 pair of files for every codehead; with 2 open in other schemes, a `:config-reload` in
    // the 1st one's Helix takes the 2nd one's colors. Upgrade: a dir per process, once it is seen.
    pub(super) fn write(&mut self) -> bool {
        let theme = dir().join("codehead");
        let Some((config, own)) = read(&self.owner).and_then(|text| config_text(&text, &self.owner, &theme)) else {
            return false;
        };

        if own {
            self.palette = None;
        }

        let palette = self.palette.unwrap_or_else(pal);

        crate::engine::write_quick(&dir().join("codehead.toml"), theme_text(&palette).as_bytes())
            .and_then(|()| crate::engine::write_quick(&dir().join("config.toml"), config.as_bytes()))
            .is_ok()
    }
}

/// Where Helix puts the selected text when codehead asks for it.
pub(super) fn selection_path() -> PathBuf {
    dir().join("selection")
}

/// codehead's config and a copy of it without language servers: Helix for a look at files.
pub(super) fn live_config() -> Option<(PathBuf, PathBuf)> {
    let (own, live) = (dir().join("config.toml"), dir().join("live.toml"));
    let mut config: toml::Table = toml::from_str(&std::fs::read_to_string(&own).ok()?).ok()?;
    let empty = || toml::Value::Table(toml::Table::new());
    let editor = config.entry("editor").or_insert_with(empty).as_table_mut()?;
    let servers = editor.entry("lsp").or_insert_with(empty).as_table_mut()?;

    servers.insert("enable".into(), false.into());
    crate::engine::write_quick(&live, toml::to_string(&config).ok()?.as_bytes()).ok()?;

    Some((own, live))
}

/// A key without ctrl or alt runs a command in insert mode (`jk` for esc), as codehead's copy of
/// the owner's config has it.
pub(super) fn insert_remaps() -> bool {
    let config = read(&dir().join("config.toml")).and_then(|text| text.parse::<toml::Table>().ok());
    let Some(config) = config else { return true };

    config
        .get("keys")
        .and_then(|keys| keys.get("insert")?.as_table())
        .is_some_and(|keys| keys.keys().any(|key| !key.contains("C-") && !key.contains("A-")))
}

fn dir() -> PathBuf {
    crate::engine::data_dir().join("helix")
}

/// The owner's Helix config: next to codehead's config dir, as Helix finds it.
pub(super) fn owner_path() -> PathBuf {
    crate::engine::config_dir().with_file_name("helix").join("config.toml")
}

/// The text of the config PATH; 0 such file: empty. None: it cannot be read (Helix says why).
fn read(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        text => text.ok(),
    }
}

/// TEXT, the config in OWNER, with codehead's keys and the theme THEME (a path without `.toml`);
/// true: it names its own, which stays. None: it is broken.
fn config_text(text: &str, owner: &Path, theme: &Path) -> Option<(String, bool)> {
    let mut config: toml::Table = toml::from_str(text).ok()?;
    let own = config.contains_key("theme");

    if !own {
        config.insert("theme".into(), theme.to_str()?.into());
    }

    super::private_keys::bind(&mut config, selection_path().to_str()?)?;

    let text = format!(
        "# codehead wrote this from {} and its own color scheme: edit that file, not this one.\n{}",
        owner.display(),
        toml::to_string(&config).ok()?
    );

    Some((text, own))
}

/// PALETTE as a Helix theme.
fn theme_text(palette: &Palette) -> String {
    let mut text = String::from("# codehead writes this from its color scheme at each start of Helix.\n");

    for (scope, like) in SYNTAX {
        let _ = writeln!(
            text,
            "{scope:?} = {:?}",
            hex(crate::ui::diff_paint::scope_color(palette, like))
        );
    }

    for (scope, style) in interface(palette) {
        let _ = writeln!(text, "{scope:?} = {{ {style} }}");
    }

    text
}

fn fg(color: Color) -> String {
    format!("fg = {:?}", hex(color))
}

fn on(text: Color, ground: Color) -> String {
    format!("{}, bg = {:?}", fg(text), hex(ground))
}

fn curl(color: Color) -> String {
    format!("underline = {{ color = {:?}, style = \"curl\" }}", hex(color))
}

/// Helix's own parts, each as the part of codehead that does the same job.
fn interface(palette: &Palette) -> Vec<(&'static str, String)> {
    [code_parts(palette), list_parts(palette), state_parts(palette)].concat()
}

/// The text area: the changes view's code background, numbers and selected lines.
fn code_parts(palette: &Palette) -> Vec<(&'static str, String)> {
    let ground = palette.surface0;
    let pill = on(palette.on_accent, palette.accent);
    let bg = |color| format!("bg = {:?}", hex(color));

    vec![
        // its fg is the border of the pickers and prompts: a modal's
        ("ui.background", on(palette.accent, ground)),
        ("ui.linenr", fg(palette.subtext0)),
        (
            "ui.linenr.selected",
            format!("{}, modifiers = [\"bold\"]", fg(palette.text)),
        ),
        ("ui.window", fg(palette.overlay0)),
        ("ui.cursor", on(palette.text, palette.overlay0)),
        (
            "ui.cursor.match",
            format!("{}, modifiers = [\"bold\"]", on(palette.text, palette.surface2)),
        ),
        ("ui.cursor.primary", pill),
        ("ui.cursorline.primary", bg(palette.surface1)),
        ("ui.cursorcolumn.primary", bg(palette.surface1)),
        // fainter than a picked row: each motion selects, and a comment must stay readable on it
        ("ui.selection", bg(palette.surface1)),
        ("ui.selection.primary", bg(tint(palette.accent, ground, 0.15))),
        ("ui.highlight", bg(palette.surface2)),
        ("ui.virtual", fg(palette.overlay0)),
        ("ui.virtual.inlay-hint", fg(palette.subtext0)),
        (
            "ui.virtual.jump-label",
            format!("{}, modifiers = [\"bold\"]", fg(palette.accent)),
        ),
        ("ui.virtual.ruler", bg(palette.surface1)),
    ]
}

/// The bg of Helix's status line.
fn bar(palette: &Palette) -> Color {
    tint(palette.surface0, palette.base, 0.5)
}

/// Helix's last row in AREA of BUF on its status line's bg: 0 theme key of Helix paints that row.
pub(super) fn paint_command_row(buf: &mut Buffer, area: Rect, worn: Option<&Worn>) {
    let Some(palette) = worn.and_then(|worn| worn.palette.as_ref()) else {
        return;
    };

    let row = Rect {
        y: area.bottom().saturating_sub(1),
        height: area.height.min(1),
        ..area
    };

    buf.set_style(row, Style::new().bg(bar(palette)));
}

/// Bars, menus, pickers: codehead's bars, dropdowns and list rows.
fn list_parts(palette: &Palette) -> Vec<(&'static str, String)> {
    let pill = format!("{}, modifiers = [\"bold\"]", on(palette.on_accent, palette.accent));
    let bar = bar(palette);
    let mode = |color| format!("{}, modifiers = [\"bold\"]", on(palette.on_accent, color));

    vec![
        ("ui.statusline", on(palette.text, bar)),
        ("ui.statusline.inactive", on(palette.subtext0, bar)),
        ("ui.statusline.normal", mode(palette.accent)),
        ("ui.statusline.insert", mode(palette.success())),
        ("ui.statusline.select", mode(palette.attention())),
        ("ui.statusline.separator", fg(palette.overlay0)),
        ("ui.bufferline", on(palette.subtext0, bar)),
        ("ui.bufferline.active", pill.clone()),
        ("ui.menu", on(palette.text, palette.on_accent)),
        ("ui.menu.selected", pill.clone()),
        ("ui.menu.scroll", on(palette.accent, palette.surface2)),
        ("ui.popup", on(palette.text, palette.base)),
        // its fg is the border, like a modal's
        ("ui.popup.info", on(palette.accent, palette.base)),
        ("ui.help", on(palette.text, palette.base)),
        ("ui.text.focus", pill),
        ("ui.text.inactive", fg(palette.subtext0)),
        ("ui.text.info", fg(palette.text)),
        // 0 color: the row's own, so a path stays readable on the pill
        ("ui.text.directory", "modifiers = []".into()),
        ("ui.picker.header.column", fg(palette.subtext0)),
        (
            "ui.picker.header.column.active",
            format!("{}, modifiers = [\"bold\"]", fg(palette.accent)),
        ),
        // the letters a filter hit; Rust's `?` too, so 0 underline and 0 color (unreadable on the pill)
        ("special", "modifiers = [\"bold\"]".into()),
    ]
}

/// Changes and diagnostics: the palette's roles.
fn state_parts(palette: &Palette) -> Vec<(&'static str, String)> {
    vec![
        ("diff.plus", fg(palette.success())),
        ("diff.minus", fg(palette.error())),
        ("diff.delta", fg(palette.info())),
        ("error", fg(palette.error())),
        ("warning", fg(palette.caution())),
        ("info", fg(palette.info())),
        ("hint", fg(palette.subtext0)),
        ("diagnostic.error", curl(palette.error())),
        ("diagnostic.warning", curl(palette.caution())),
        ("diagnostic.info", curl(palette.info())),
        ("diagnostic.hint", curl(palette.subtext0)),
        ("diagnostic.unnecessary", "modifiers = [\"dim\"]".into()),
        ("diagnostic.deprecated", "modifiers = [\"crossed_out\"]".into()),
        ("markup.strikethrough", "modifiers = [\"crossed_out\"]".into()),
        ("ui.debug.breakpoint", fg(palette.error())),
        ("ui.debug.active", fg(palette.attention())),
    ]
}

#[cfg(test)]
#[path = "code_helix_theme_tests.rs"]
mod tests;
