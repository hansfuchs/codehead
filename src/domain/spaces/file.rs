//! Writes of a space file: only the changed keys, and the file goes back when the check after a write fails.

use std::path::Path;

use toml_edit::{Array, DocumentMut, Item};

use super::{SEEDS, Space, load};

/// The file of space ID in DIR.
fn path_of(dir: &Path, id: &str) -> std::path::PathBuf {
    dir.join(format!("{id}.toml"))
}

/// Writes the keys of AFTER that differ from BEFORE. Err: the write or the check of every space failed (file back).
pub(crate) fn save(dir: &Path, before: &Space, after: &Space) -> Result<(), String> {
    let path = path_of(dir, &after.id);
    let label = format!("spaces/{}.toml", after.id);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|error| format!("{label}: {error}"))?;

    let texts = [
        (&["name"][..], &before.name, &after.name),
        (&["github", "user"], &before.github.user, &after.github.user),
        (&["github", "ssh_key"], &before.github.ssh_key, &after.github.ssh_key),
        (&["git", "email"], &before.git.email, &after.git.email),
        (&["home"], &before.home, &after.home),
    ];

    for (key, _, new) in texts.into_iter().filter(|(_, old, new)| old != new) {
        let item = (!new.is_empty()).then(|| toml_edit::value(new.as_str()));

        set(&mut doc, key, item, &label)?;
    }

    let lists = [
        (&["roots"][..], &before.roots, &after.roots),
        (&["github", "owners"], &before.github.owners, &after.github.owners),
        (&["subscriptions"], &before.subscriptions, &after.subscriptions),
        (&["mcp"], &before.mcp, &after.mcp),
    ];

    for (key, old, new) in lists.into_iter().filter(|(_, old, new)| old != new) {
        let merged = merged(list_of(&doc, key), old, new);
        let array: Array = merged.iter().map(String::as_str).collect();

        set(&mut doc, key, Some(toml_edit::value(array)), &label)?;
    }

    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;

    write_checked(dir, &path, &text, &doc.to_string())
}

/// The texts of the list KEY in DOC; None: 0 such key.
fn list_of(doc: &DocumentMut, key: &[&str]) -> Option<Vec<String>> {
    let first = doc.get(key[0])?;
    let item = key.get(1).map_or(Some(first), |name| first.get(name))?;

    Some(
        item.as_array()?
            .iter()
            .filter_map(|text| Some(text.as_str()?.to_string()))
            .collect(),
    )
}

/// The change OLD → NEW on the list the file has now: what another writer added since OLD stays.
fn merged(found: Option<Vec<String>>, old: &[String], new: &[String]) -> Vec<String> {
    let Some(mut found) = found.filter(|found| found != old) else {
        return new.to_vec();
    };

    found.retain(|text| new.contains(text) || !old.contains(text));

    for text in new {
        if !old.contains(text) && !found.contains(text) {
            found.push(text.clone());
        }
    }

    found
}

/// KEY (`name`, or `github`, `user`) of DOC set to ITEM; None: the key removed.
fn set(doc: &mut DocumentMut, key: &[&str], item: Option<Item>, label: &str) -> Result<(), String> {
    let [table, name] = key else {
        match item {
            Some(item) => doc[key[0]] = item,
            None => {
                let _ = doc.remove(key[0]);
            }
        }

        return Ok(());
    };

    if doc.get(table).is_none() && item.is_some() {
        doc[*table] = toml_edit::table();
    }

    let Some(found) = doc.get_mut(table) else {
        return Ok(());
    };

    let found = found
        .as_table_like_mut()
        .ok_or_else(|| format!("{label}: {table} must be a table"))?;

    match item {
        Some(item) => {
            let _ = found.insert(name, item);
        }
        None => {
            let _ = found.remove(name);
        }
    }

    Ok(())
}

/// REPO joins space ID: its folder into `roots`, its OWNER into `github.owners` when 0 space lists it yet.
pub(crate) fn adopt(dir: &Path, id: &str, repo: &Path, owner: Option<(&str, &str)>) -> Result<(), String> {
    let spaces = load(dir)?;
    let before = spaces
        .iter()
        .find(|space| space.id == id)
        .ok_or_else(|| format!("0 space {id}"))?;
    let mut after = before.clone();
    let root = crate::infra::paths::tilde(repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf()));

    if !after.roots.contains(&root) {
        after.roots.push(root);
    }

    let unlisted = owner.filter(|(host, name)| !spaces.iter().any(|space| super::lists_owner(space, host, name)));

    if let Some((host, name)) = unlisted {
        let entry = if host == "github.com" {
            name.to_string()
        } else {
            format!("{host}/{name}")
        };

        after.github.owners.push(entry);
    }

    save(dir, before, &after)
}

/// The subscription KEY (`codex@personal`) joins space ID of DIR. Err: another space holds it.
pub(crate) fn add_subscription(dir: &Path, id: &str, key: &str) -> Result<(), String> {
    let spaces = load(dir)?;
    if let Some(holder) = spaces
        .iter()
        .find(|space| space.id != id && space.subscriptions.iter().any(|held| held == key))
    {
        return Err(format!("{key} is in space {}", holder.name));
    }

    let before = spaces
        .iter()
        .find(|space| space.id == id)
        .ok_or_else(|| format!("0 space {id}"))?;
    let mut after = before.clone();

    if !after.subscriptions.iter().any(|held| held == key) {
        after.subscriptions.push(key.to_string());
    }

    save(dir, before, &after)
}

/// The file of space ID gone.
pub(crate) fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let path = path_of(dir, id);

    std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The file of space ID is as `seed` wrote it: only name, subscriptions and the color older versions wrote.
pub(crate) fn untouched_seed(dir: &Path, id: &str) -> bool {
    if !SEEDS.iter().any(|(seed, _)| *seed == id) {
        return false;
    }

    let Ok(text) = std::fs::read_to_string(path_of(dir, id)) else {
        return false;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return false;
    };

    let known = table
        .keys()
        .all(|key| ["name", "color", "subscriptions"].contains(&key.as_str()));
    let named = table.get("name").and_then(toml::Value::as_str) == Some(id);

    known && named
}

/// Writes TEXT to PATH; when the spaces then fail their check, puts BEFORE back (0 bytes: removes).
pub(super) fn write_checked(dir: &Path, path: &Path, before: &str, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| error.to_string())?;

    let Err(error) = load(dir) else {
        return Ok(());
    };

    let restored = if before.is_empty() {
        std::fs::remove_file(path)
    } else {
        std::fs::write(path, before)
    };

    restored.map_err(|restore| format!("{error}; restore failed: {restore}"))?;
    Err(error)
}

#[cfg(test)]
#[path = "spaces_file_tests.rs"]
mod tests;
