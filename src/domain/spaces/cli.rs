//! `codehead space`: list the spaces, add 1, add a folder to 1.

use std::path::Path;

use super::file::write_checked;
use super::{COLORS, dir, load, valid_id};

const USAGE: &str = "usage: codehead space [list | add <id> [sky|mauve|teal|peach] | folder <id> <path>]";

/// `codehead space …`: see `USAGE`.
pub(crate) fn main(args: &[String]) -> ! {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();

    // the shipped spaces first: an `add` into 0 dir would skip them for good
    let _ = super::all();

    let outcome = match words.as_slice() {
        [] | ["list"] => list(&dir()),
        ["add", id] => add(&dir(), id, COLORS[0]),
        ["add", id, color] => add(&dir(), id, color),
        ["folder", id, path] => folder(&dir(), id, Path::new(path)),
        _ => Err(USAGE.to_string()),
    };

    match outcome {
        Ok(done) => println!("{done}"),
        Err(error) => crate::infra::terminal::fail(&error, 1),
    }

    std::process::exit(0)
}

/// 1 line per space: id, name, color, folders, GitHub owners, subscriptions.
pub(super) fn list(dir: &Path) -> Result<String, String> {
    let spaces = load(dir)?;
    if spaces.is_empty() {
        return Ok(format!("0 spaces. {USAGE}"));
    }

    let lines: Vec<String> = spaces
        .iter()
        .map(|space| {
            format!(
                "{}  {}  {}  folders: {}  github: {}  subscriptions: {}",
                space.id,
                space.name,
                space.color,
                space.roots.join(", "),
                space.github.owners.join(", "),
                space.subscriptions.join(", "),
            )
        })
        .collect();

    Ok(lines.join("\n"))
}

/// Writes `<id>.toml` with its name and color.
pub(super) fn add(dir: &Path, id: &str, color: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err(format!("space {id}: id: only a-z, 0-9 and -"));
    }

    if !COLORS.contains(&color) {
        return Err(format!("color {color}: 1 of {}", COLORS.join(", ")));
    }

    let path = dir.join(format!("{id}.toml"));
    if path.exists() {
        return Err(format!("space {id}: already there"));
    }

    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    write_checked(dir, &path, "", &format!("name = \"{id}\"\ncolor = \"{color}\"\n"))?;

    Ok(format!("space {id} added: {}", crate::infra::paths::tilde(&path)))
}

/// Adds the folder PATH (it must exist) to the space ID.
pub(super) fn folder(dir: &Path, id: &str, path: &Path) -> Result<String, String> {
    let file = dir.join(format!("{id}.toml"));
    let before = std::fs::read_to_string(&file).map_err(|error| format!("space {id}: {error}"))?;
    let real = path
        .canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let root = crate::infra::paths::tilde(&real);

    let mut doc = before
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("spaces/{id}.toml: {error}"))?;

    if !doc.contains_key("roots") {
        doc["roots"] = toml_edit::value(toml_edit::Array::new());
    }

    let roots = doc["roots"]
        .as_array_mut()
        .ok_or_else(|| format!("spaces/{id}.toml: roots must be a list"))?;
    if roots.iter().any(|known| known.as_str() == Some(root.as_str())) {
        return Ok(format!("space {id}: folder {root} already there"));
    }

    roots.push(root.as_str());
    write_checked(dir, &file, &before, &doc.to_string())?;

    Ok(format!("space {id}: folder {root} added"))
}
