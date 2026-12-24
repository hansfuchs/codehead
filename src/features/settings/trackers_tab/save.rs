use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, value};

use super::{KINDS, Row, TrackersTab, text_index, texts};
use crate::infra::trackers::{Kind, States};

impl TrackersTab {
    /// Kind to the next (FORWARD) or the one before: the file written at once.
    pub(super) fn cycle_kind(&mut self, forward: bool) {
        let at = KINDS.iter().position(|kind| *kind == self.kind).unwrap_or(0);
        let next = if forward { at + 1 } else { at + KINDS.len() - 1 };
        let team = self.texts[0].text();

        self.kind = KINDS[next % KINDS.len()];

        // state names are the old kind's own (a Linear state is no GitHub label)
        self.texts = texts(self.kind, [&team, "", "", ""]);
        self.check_key();
        self.save();
    }

    pub(super) fn toggle_status(&mut self) {
        self.status = !self.status;
        self.save();
    }

    /// The fields → `.codehead/tracker.toml`. Its other keys and comments stay.
    pub(super) fn save(&mut self) {
        let Some(repo) = self.repo.clone() else {
            self.note = "0 git repo: pick a repo on the task screen".into();
            self.error = true;
            return;
        };

        let result = match self.kind {
            None => remove(&repo, &mut self.removed),
            Some(kind) => write(&repo, kind, self),
        };

        self.error = result.is_err();
        self.note = result.unwrap_or_else(|error| format!("not saved: {error}"));
    }

    /// The typed key → the keychain. The field empties: the key never shows again.
    pub(super) fn store_key(&mut self) {
        let secret = std::mem::take(&mut self.secret);
        if secret.trim().is_empty() {
            return;
        }

        match crate::infra::trackers::store_linear_key(&secret) {
            Ok(()) => {
                self.has_key = Some(true);
                self.note = "Linear key stored in the keychain (codehead/linear)".into();
                self.error = false;
            }
            Err(error) => {
                self.note = error;
                self.error = true;
            }
        }
    }
}

fn remove(repo: &Path, removed: &mut String) -> Result<String, String> {
    let path = crate::infra::trackers::config_path(repo);
    if !path.is_file() {
        return Ok("0 tracker".into());
    }

    *removed = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok("0 tracker: .codehead/tracker.toml removed".into())
}

fn write(repo: &Path, kind: Kind, tab: &TrackersTab) -> Result<String, String> {
    let path = crate::infra::trackers::config_path(repo);

    let old = match std::fs::read_to_string(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => tab.removed.clone(),
        read => read.map_err(|error| format!("{}: {error}", path.display()))?,
    };

    let mut doc = old
        .parse::<DocumentMut>()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let field = |row: Row| text_index(row).map_or_default(|i| tab.texts[i].text().trim().to_string());

    if !doc.get("tracker").is_some_and(Item::is_table) {
        doc["tracker"] = Item::Table(Table::new());
    }

    let tracker = &mut doc["tracker"];
    let team = field(Row::Team);

    tracker["kind"] = value(kind_key(kind));
    tracker["status"] = value(tab.status);

    if team.is_empty() || kind != Kind::Linear {
        remove_key(tracker, "team");
    } else {
        tracker["team"] = value(team);
    }

    let names = [field(Row::Started), field(Row::Review), field(Row::Done)];

    if names.iter().all(String::is_empty) {
        remove_key(tracker, "states");
    } else {
        tracker["states"] = states_table(kind, names);
    }

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }

    crate::engine::write_atomic(&path, doc.to_string().as_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))?;

    Ok(format!("{} saved: .codehead/tracker.toml", kind.label()))
}

fn remove_key(tracker: &mut Item, key: &str) {
    if let Some(table) = tracker.as_table_mut() {
        table.remove(key);
    }
}

/// The state names: an empty one → the kind's default (Linear: its workflow name).
fn states_table(kind: Kind, names: [String; 3]) -> Item {
    let defaults = States::of(kind);
    let [started, review, done] = names;
    let pick = |name: String, default: String| if name.is_empty() { default } else { name };
    let mut table = Table::new();

    table["started"] = value(pick(started, defaults.started));
    table["review"] = value(pick(review, defaults.review));
    table["done"] = value(pick(done, defaults.done));

    Item::Table(table)
}

/// KIND as tracker.toml names it.
fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Github => "github",
        Kind::Gitlab => "gitlab",
        Kind::Linear => "linear",
    }
}
