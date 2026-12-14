//! Spaces: the walls between work and private. 1 file per space, `spaces/<id>.toml` in the config
//! dir: its folders, GitHub owners, subscriptions. A thread's space is fixed at its start.

mod cli;
pub(crate) mod file;

use std::path::{Path, PathBuf};

pub(crate) use cli::main;

/// The colors a space can take: 1 per space, its threads' mark.
pub(crate) const COLORS: [&str; 4] = ["sky", "mauve", "teal", "peach"];

/// The spaces codehead ships with (`seed`): id, color, the account names that go into it.
const SEEDS: [(&str, &str, &[&str]); 2] = [
    ("personal", "mauve", &["personal", "private"]),
    ("work", "sky", &["work"]),
];

/// 1 space, as its file holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Space {
    /// The file stem: `work` for `spaces/work.toml`.
    #[serde(skip)]
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) color: String,
    /// Folders (`~/projects/work`): a repo under 1 of them is in the space.
    pub(crate) roots: Vec<String>,
    pub(crate) github: Github,
    pub(crate) git: Git,
    /// Subscription keys (`claude@work`; `claude`: the default login): each in 1 space at most.
    pub(crate) subscriptions: Vec<String>,
    /// The home repo of its threads ($`CODEHEAD_HOME_REPO`). Empty: the setting `home`.
    pub(crate) home: String,
    /// codehead MCP servers of its threads (names in `mcp.toml`).
    pub(crate) mcp: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Github {
    pub(crate) user: String,
    /// `owner` (github.com) or `host/owner`: a repo with its origin there is in the space.
    pub(crate) owners: Vec<String>,
    /// The ssh key of its pushes. Empty: owner check only.
    pub(crate) ssh_key: String,
}

/// The git identity of its threads' commits.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Git {
    pub(crate) email: String,
}

/// The spaces dir: `~/.config/codehead/spaces` (a temp dir in tests).
pub(crate) fn dir() -> PathBuf {
    if cfg!(test) {
        return crate::engine::data_dir().join("spaces");
    }

    crate::engine::config_dir().join("spaces")
}

/// The spaces of `dir()`; 0 dir: the shipped ones first (`seed`). shortcut: a broken file → 0
/// spaces here (`codehead space` shows why); a wall (phase 3) must refuse instead.
pub(crate) fn all() -> Vec<Space> {
    all_in(&dir())
}

/// The spaces of DIR, seeded first when it is missing (`all`).
pub(crate) fn all_in(dir: &Path) -> Vec<Space> {
    if !dir.exists() {
        let _ = seed(dir, &accounts());
    }

    load(dir).unwrap_or_default()
}

/// The accounts of this machine as subscription keys: `claude@work`, `codex@personal`.
pub(crate) fn accounts() -> Vec<String> {
    crate::engine::accounts::PROVIDERS
        .iter()
        .flat_map(|provider| {
            crate::engine::accounts::names(provider)
                .into_iter()
                .map(|name| crate::engine::accounts::key(provider, Some(&name)))
        })
        .collect()
}

/// The shipped spaces, `personal` (mauve) and `work` (sky): id, color, the ACCOUNTS of its names.
pub(crate) fn shipped(accounts: &[String]) -> Vec<(&'static str, &'static str, Vec<String>)> {
    SEEDS
        .iter()
        .map(|(id, color, names)| {
            let subscriptions = accounts
                .iter()
                .filter(|key| key.split_once('@').is_some_and(|(_, name)| names.contains(&name)))
                .cloned()
                .collect();

            (*id, *color, subscriptions)
        })
        .collect()
}

/// DIR absent: the `shipped` spaces written. Other accounts and the default logins stay in 0
/// space: the owner assigns them. DIR there (empty too: the owner deleted both): 0 write.
pub(crate) fn seed(dir: &Path, accounts: &[String]) -> Result<(), String> {
    if dir.exists() {
        return Ok(());
    }

    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;

    for (id, color, subscriptions) in shipped(accounts) {
        let text = format!("name = \"{id}\"\ncolor = \"{color}\"\nsubscriptions = {subscriptions:?}\n");
        let path = dir.join(format!("{id}.toml"));

        std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    }

    Ok(())
}

/// The space ID of a thread. Ok(None): 0 space. Err: its file is gone or broken: a thread of a
/// space never runs as 1 of 0 space.
pub(crate) fn find(id: Option<&str>) -> Result<Option<Space>, String> {
    let Some(id) = id else {
        return Ok(None);
    };

    load(&dir())?
        .into_iter()
        .find(|space| space.id == id)
        .map(Some)
        .ok_or_else(|| format!("space {id}: 0 such space (codehead space list)"))
}

/// The home repo of a thread in SPACE: its `home` (0 dir: none, never another space's), else the
/// setting `home`.
pub(crate) fn home_repo(space: Option<&Space>) -> Option<PathBuf> {
    match space.map(|space| space.home.as_str()).filter(|home| !home.is_empty()) {
        Some(home) => Some(crate::infra::config::expand(home)).filter(|path| path.is_dir()),
        None => crate::infra::config::home_repo(),
    }
}

/// Each `*.toml` of DIR, checked. 0 dir: 0 spaces (today's behavior).
pub(crate) fn load(dir: &Path) -> Result<Vec<Space>, String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };

    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
        .collect();

    paths.sort();

    let spaces = paths.iter().map(|path| parse(path)).collect::<Result<Vec<_>, _>>()?;

    unique(&spaces, "subscription", |space| space.subscriptions.clone())?;

    unique(&spaces, "folder", |space| {
        space
            .roots
            .iter()
            .map(|root| crate::infra::config::expand(root).display().to_string())
            .collect()
    })?;

    unique(&spaces, "github owner", |space| {
        space.github.owners.iter().map(|owner| owner.to_lowercase()).collect()
    })?;

    Ok(spaces)
}

fn parse(path: &Path) -> Result<Space, String> {
    let id = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let label = format!("spaces/{id}.toml");

    if !valid_id(&id) {
        return Err(format!("{label}: file name: only a-z, 0-9 and -"));
    }

    let text = std::fs::read_to_string(path).map_err(|error| format!("{label}: {error}"))?;
    let mut space: Space = toml::from_str(&text).map_err(|error| format!("{label}: {error}"))?;

    if space.color.is_empty() {
        space.color = COLORS[0].to_string();
    }

    if !COLORS.contains(&space.color.as_str()) {
        return Err(format!("{label}: color {:?}: 1 of {}", space.color, COLORS.join(", ")));
    }

    if space.name.trim().is_empty() {
        space.name.clone_from(&id);
    }

    space.id = id;

    Ok(space)
}

/// A space id: a file stem of a-z, 0-9 and -.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
}

/// Err when 1 value of VALUES is in 2 spaces: it names both.
fn unique(spaces: &[Space], what: &str, values: impl Fn(&Space) -> Vec<String>) -> Result<(), String> {
    let clash = spaces.iter().enumerate().find_map(|(i, space)| {
        values(space).into_iter().find_map(|value| {
            let other = spaces[..i].iter().find(|other| values(other).contains(&value))?;

            Some(format!("{what} {value} in 2 spaces: {} and {}", other.id, space.id))
        })
    });

    clash.map_or(Ok(()), Err)
}

/// The space of the repo at PATH: the space with the longest folder above it.
/// shortcut: symlinks are not resolved; a folder reached by a link misses. Resolve when 1 does.
pub(crate) fn of_repo<'a>(spaces: &'a [Space], path: &Path) -> Option<&'a Space> {
    spaces
        .iter()
        .flat_map(|space| {
            space
                .roots
                .iter()
                .map(move |root| (space, crate::infra::config::expand(root)))
        })
        .filter(|(_, root)| path.starts_with(root))
        .max_by_key(|(_, root)| root.components().count())
        .map(|(space, _)| space)
}

/// Host and owner of a git remote URL, lower case: `git@host:owner/repo`,
/// `ssh://[user@]host[:port]/owner/repo`, `https://host/owner/repo`.
pub(crate) fn remote_owner(url: &str) -> Option<(String, String)> {
    let url = url.trim();

    let (authority, path) = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        None => url.split_once(':')?,
    };

    let host = authority.rsplit('@').next()?.split(':').next()?;
    let owner = path.split('/').next()?;
    if host.is_empty() || owner.is_empty() {
        return None;
    }

    Some((host.to_lowercase(), owner.to_lowercase()))
}

/// The space of a repo with its origin at URL: the space that lists its owner.
pub(crate) fn of_remote<'a>(spaces: &'a [Space], url: &str) -> Option<&'a Space> {
    let (host, owner) = remote_owner(url)?;

    spaces.iter().find(|space| lists_owner(space, &host, &owner))
}

/// SPACE lists OWNER at HOST (lower case) among its GitHub owners: `owner` for github.com,
/// `host/owner` elsewhere.
pub(crate) fn lists_owner(space: &Space, host: &str, owner: &str) -> bool {
    space.github.owners.iter().any(|entry| {
        let entry = entry.to_lowercase();

        match entry.split_once('/') {
            Some((entry_host, entry_owner)) => entry_host == host && entry_owner == owner,
            None => host == "github.com" && entry == owner,
        }
    })
}

/// A thread or agent of space ONE and 1 of space OTHER meet (a thread reads or hands off to the
/// other, an agent joins the thread): the same space, or 1 of them in 0 space (a thread from
/// before spaces sees every thread; an agent of 0 space works in any space).
pub(crate) fn meet(one: Option<&str>, other: Option<&str>) -> bool {
    one.is_none() || other.is_none() || one == other
}

/// The tool NAME (a codehead MCP server, a tracker kind, an endpoint) reaches a thread of SPACE:
/// 0 space, or SPACE lists it in `mcp`, or 0 space of SPACES does. shortcut: a tool in 0 space's
/// list reaches every thread; the owner picks its space at its 1st use once the UI asks (phase 4).
pub(crate) fn tool_reaches(spaces: &[Space], name: &str, space: Option<&str>) -> bool {
    let listing: Vec<&str> = spaces
        .iter()
        .filter(|listed| listed.mcp.iter().any(|tool| tool == name))
        .map(|listed| listed.id.as_str())
        .collect();

    space.is_none() || listing.is_empty() || listing.iter().any(|id| Some(*id) == space)
}

/// The space of the repo at DIR: by folder, else by the owner of its origin. None: the owner
/// picks (phase 4); until then the thread has 0 space.
pub(crate) fn of_dir<'a>(spaces: &'a [Space], dir: &Path) -> Option<&'a Space> {
    if spaces.is_empty() {
        return None;
    }

    of_repo(spaces, dir).or_else(|| {
        let url = crate::infra::git::origin_url(dir)?;

        of_remote(spaces, &url)
    })
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "spaces_walls_tests.rs"]
mod walls_tests;
