//! A form of codehead.toml settings: the codehead sections, the harnesses. 1 row per setting;
//! a change applies at once: codehead.toml is written, the app applies it. An invalid value:
//! 0 write, the setting as it was, the error shows.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ratatui::layout::{Position, Rect};

use super::kinds::{self, Kind};
use super::page::Page;
use super::{Section, Spec};
use crate::infra::config;
use crate::ui::textarea::TextArea;
use crate::ui::theme;

/// A click target of the last draw.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Hit {
    /// The row of setting I.
    Row(usize),
    /// Row J of the open page (an option, an entry, the add row).
    Pick(usize),
}

pub(crate) struct Form {
    pub(super) path: PathBuf,
    pub(super) specs: Vec<Spec>,
    pub(super) sections: Vec<Section>,
    /// 1 section at a time (the rail picks it). Else: all, each under its heading.
    pub(super) paged: bool,
    /// The files as read: the base of the next save.
    base: Option<config::Layers>,
    saved: config::File,
    /// 1 per spec, as the file holds it. "": unset, the default holds.
    pub(crate) values: Vec<String>,
    pub(crate) section: usize,
    /// The setting the keys go to.
    pub(crate) focus: usize,
    /// Only the settings with a value of their own, of every section.
    pub(crate) changed_only: bool,
    /// The input in the focused row (a text, a path, a color, a key).
    pub(crate) edit: Option<TextArea>,
    /// The options or the entries of the focused setting, in place of the rows.
    pub(crate) page: Option<Page>,
    pub(super) offset: usize,
    pub(super) hits: Vec<(Rect, Hit)>,
    pub(super) status: String,
    pub(super) error: bool,
    pub(super) paths: crate::ui::paths::Paths,
    /// Written to codehead.toml, not yet applied by the app.
    applied: Option<config::File>,
}

impl Form {
    /// The codehead sections.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self::with(
            path,
            super::schema::SPECS.to_vec(),
            super::schema::SECTIONS.to_vec(),
            true,
        )
    }

    pub(crate) fn with(path: PathBuf, specs: Vec<Spec>, sections: Vec<Section>, paged: bool) -> Self {
        let mut form = Self {
            path,
            values: vec![String::new(); specs.len()],
            specs,
            sections,
            paged,
            base: None,
            saved: config::File::default(),
            section: 0,
            focus: 0,
            changed_only: false,
            edit: None,
            page: None,
            offset: 0,
            hits: Vec::new(),
            status: String::new(),
            error: false,
            paths: crate::ui::paths::Paths::directory(&config::home()),
            applied: None,
        };

        form.reload();
        form
    }

    /// The files read again: every value from them. None: 0 read, the error shows.
    pub(crate) fn reload(&mut self) -> Option<config::File> {
        self.edit = None;
        self.page = None;
        self.paths.reset_input();

        match config::read_layers(&self.path) {
            Ok(layers) => Some(self.load(layers)),
            Err(error) => {
                self.status = error;
                self.error = true;
                None
            }
        }
    }

    fn load(&mut self, layers: config::Layers) -> config::File {
        let file = layers.merged();

        self.values = self.specs.iter().map(|spec| held(&file, spec)).collect();
        self.base = Some(layers);
        self.saved = file.clone();
        self.status.clear();
        self.error = false;

        file
    }

    /// The settings of section SECTION.
    pub(super) fn range(&self, section: usize) -> std::ops::Range<usize> {
        let start = self.sections.get(section).map_or(0, |found| found.start);
        let end = self
            .sections
            .get(section + 1)
            .map_or(self.specs.len(), |next| next.start);

        start..end
    }

    pub(super) fn section_of(&self, i: usize) -> usize {
        self.sections
            .iter()
            .rposition(|section| section.start <= i)
            .unwrap_or(0)
    }

    /// The settings with a row now, in order.
    pub(super) fn visible(&self) -> Vec<usize> {
        if self.changed_only {
            return (0..self.specs.len()).filter(|&i| !self.values[i].is_empty()).collect();
        }

        if self.paged {
            return self.range(self.section).collect();
        }

        (0..self.specs.len()).collect()
    }

    /// The settings with a value of their own.
    pub(super) fn changed(&self) -> usize {
        self.values.iter().filter(|value| !value.is_empty()).count()
    }

    pub(super) fn kind(&self) -> Kind {
        self.specs.get(self.focus).map_or(Kind::Text, |spec| spec.kind)
    }

    /// What holds while setting I has 0 value of its own.
    pub(super) fn default_of(&self, i: usize) -> String {
        let spec = &self.specs[i];

        if let Some(name) = spec.key.strip_prefix("colors.").filter(|color| *color != "scheme") {
            let scheme = self
                .saved
                .scheme
                .clone()
                .unwrap_or_else(|| theme::default_preset().into());
            let palette = theme::Palette::preset(&scheme).unwrap_or(theme::PRESETS[0].1);

            return palette
                .get(name)
                .map_or_default(|color| format!("{} ({scheme})", theme::hex(color)));
        }

        if !spec.unset.is_empty() {
            return spec.unset.into();
        }

        if let Some(default) = super::harness_tab::default_of(spec.key) {
            return default;
        }

        if let Some(default) = config::defaults().get(spec.key) {
            return default;
        }

        let always = spec.kind.entries().map_or("", |entries| entries.always);

        if always.is_empty() {
            "none".into()
        } else {
            always.into()
        }
    }

    /// Section SECTION opens, the keys on its 1st setting.
    pub(crate) fn open_section(&mut self, section: usize) {
        self.commit();
        self.page = None;
        self.changed_only = false;
        self.section = section.min(self.sections.len().saturating_sub(1));
        self.focus = self.range(self.section).start;
        self.offset = 0;
    }

    /// Setting I shows, with the keys.
    pub(crate) fn show(&mut self, i: usize) {
        self.open_section(self.section_of(i));
        self.focus = i;
    }

    /// The keys arrive: on a setting with a row.
    pub(crate) fn focus_input(&mut self) {
        let visible = self.visible();

        if !visible.contains(&self.focus) {
            self.focus = visible.first().copied().unwrap_or(0);
        }
    }

    /// VALUE for setting I → codehead.toml. False: invalid, 0 write, the setting as it was.
    pub(crate) fn set(&mut self, i: usize, value: &str) -> bool {
        let before = std::mem::replace(&mut self.values[i], value.trim().to_string());
        if self.values[i] == before {
            return true;
        }

        if let Err(error) = self.save() {
            self.values[i] = before;
            self.status = format!("not applied: {error}");
            self.error = true;
            return false;
        }

        let label = self.specs[i].label;

        self.status = if self.values.get(i).is_some_and(String::is_empty) {
            format!("{label}: default")
        } else {
            format!("{label}: applied")
        };

        self.error = false;

        true
    }

    fn save(&mut self) -> Result<(), String> {
        let file = self.file()?;
        let base = self.base.as_ref().ok_or("reload config before save")?;
        let layers = config::save_layers(base, &file)?;

        // a new home or device: other files, other values → the rows from them
        let moved = layers.merged() != file;

        self.base = Some(layers);
        self.saved = file.clone();
        self.applied = Some(file);

        if moved && let Some(reloaded) = self.reload() {
            self.applied = Some(reloaded);
        }

        Ok(())
    }

    /// The file of the values. Err: the 1st invalid value.
    fn file(&self) -> Result<config::File, String> {
        let mut file = self.saved.clone();

        for (spec, value) in self.specs.iter().zip(&self.values) {
            put(&mut file, spec, value)?;
        }

        Ok(file)
    }

    /// The keys leave the form: the text of an open input applies.
    pub(crate) fn commit(&mut self) {
        if let Some(input) = self.edit.take() {
            self.set(self.focus, &input.text());
        }

        self.paths.reset_input();
    }

    /// ctrl+r: the files read again, the app applies them.
    pub(crate) fn read_again(&mut self) {
        self.applied = self.reload();
    }

    /// Settings written since the last call: for the app to apply.
    pub(crate) fn take_applied(&mut self) -> Option<config::File> {
        self.applied.take()
    }

    pub(crate) fn paste(&mut self, text: &str) {
        let text = text.replace(['\n', '\r'], "");

        if let Some(input) = self.edit.as_mut().or_else(|| self.page.as_mut().and_then(Page::input)) {
            input.insert(&text);
        }
    }

    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        self.paths.row_at(at).or_else(|| {
            self.hits
                .iter()
                .find(|(rect, _)| rect.contains(at))
                .map(|(rect, _)| *rect)
        })
    }
}

/// What FILE holds for SPEC. "": 0 value of its own.
fn held(file: &config::File, spec: &Spec) -> String {
    if spec.kind.alias() {
        let pairs: Vec<_> = file.aliases.clone().into_iter().collect();

        return kinds::join_pairs(&pairs, true);
    }

    file.get(spec.key).unwrap_or_default()
}

/// VALUE of SPEC → FILE. Err: invalid.
fn put(file: &mut config::File, spec: &Spec, value: &str) -> Result<(), String> {
    if spec.kind.alias() {
        file.aliases = aliases_of(value)?;
        return Ok(());
    }

    if !value.is_empty() {
        config::validate(spec.key, value)?;
    }

    file.set(spec.key, (!value.is_empty()).then(|| value.to_string()));

    Ok(())
}

fn aliases_of(value: &str) -> Result<BTreeMap<String, String>, String> {
    let mut aliases = BTreeMap::new();

    for (name, target) in kinds::split_pairs(value, true) {
        config::validate_alias(&name, &target)?;

        if aliases.insert(name.clone(), target).is_some() {
            return Err(format!("duplicate alias: {name}"));
        }
    }

    Ok(aliases)
}

#[cfg(test)]
#[path = "settings_form_tests.rs"]
mod tests;
