//! The walls between spaces (walls 1 and 7 of the spaces plan), host side. A sandbox of a thread
//! of a space reads 0 folder of another space, 0 worktree of another space's thread, 0 record of
//! a thread outside its space, 0 Claude scratchpad of a hidden folder. The spaces' files stay
//! read only (`policy::codehead_files`: the config dir). A thread of 0 space: 0 wall.

use std::path::{Path, PathBuf};

use crate::domain::sandbox_access::{Access, Level, Template};
use crate::domain::spaces::Space;
use crate::engine::store::Thread;
use crate::infra::sandbox::{Policy, Rule};

/// What a thread of a space hears when its agent's sandbox is off with 2+ spaces.
pub(crate) const REFUSAL: &str = "sandbox off reaches other spaces: owner confirms with >sandbox";

/// Data dir entries every sandbox reads: codehead's builds (its MCP server runs there), the git
/// and gh shims, the model list, the usage limits.
const SHARED: [&str; 4] = ["bin", "shim", "models.json", "limits.json"];

/// What the walls of 1 thread add to its policy.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Walls {
    /// Other spaces' folders and their threads' checkouts, the data dir, the drafts.
    pub hide: Vec<PathBuf>,
    /// Inside a hidden path, at its level: the own folders, what the space's threads keep in the
    /// data dir, what every sandbox reads there.
    pub show: Vec<(PathBuf, Level)>,
    /// Claude's scratchpads by folder (`Policy::patterns`).
    pub patterns: Vec<(Rule, String)>,
}

/// Where the walls stand.
pub(crate) struct Ground<'a> {
    pub spaces: &'a [Space],
    /// Every thread record, sub-threads too.
    pub threads: &'a [Thread],
    pub data: PathBuf,
    /// Claude Code's scratchpads (`/tmp/claude-<uid>`): 1 dir per folder it runs in, its name
    /// `infra::claude::project_name` (the TMPDIR of the sandbox does not move it).
    pub scratch: PathBuf,
    /// The owner's unsent tasks (`domain::drafts`): 0 thread id in them.
    pub drafts: PathBuf,
}

/// The walls of THREAD under TEMPLATE on GROUND. 0 space, or its space gone: none.
pub(crate) fn of(thread: &Thread, template: Template, ground: &Ground) -> Walls {
    let Some(own) = ground
        .spaces
        .iter()
        .find(|space| Some(space.id.as_str()) == thread.space.as_deref())
    else {
        return Walls::default();
    };

    let mine = own_paths(thread);
    let mut folders: Vec<PathBuf> = ground
        .spaces
        .iter()
        .filter(|space| space.id != own.id)
        .flat_map(roots)
        .collect();

    folders.extend(foreign(thread, ground.threads));
    folders.retain(|path| !mine.contains(path));
    folders.sort();
    folders.dedup();

    let own_roots = roots(own);
    let mut hide = folders.clone();

    hide.extend([ground.data.clone(), ground.drafts.clone()]);

    let show = shown(thread, template, ground, &own_roots, &hide);
    let mut open: Vec<PathBuf> = own_roots;

    open.extend(mine);
    open.extend(show.iter().map(|(path, _)| path.clone()));

    let closed: Vec<PathBuf> = folders.into_iter().chain([ground.data.clone()]).collect();

    hide.extend(scratch_dirs(&ground.scratch, &closed, &open));

    Walls {
        hide,
        show,
        patterns: patterns(&ground.scratch, &ground.data, &closed, &open),
    }
}

/// The walls of THREAD's sandbox under TEMPLATE, from the spaces' files and the thread records.
pub(crate) fn of_thread(thread: Option<&Thread>, template: Template) -> Walls {
    let Some(thread) = thread.filter(|thread| thread.space.is_some()) else {
        return Walls::default();
    };

    let spaces = crate::domain::spaces::load(&crate::domain::spaces::dir()).unwrap_or_default();
    let threads = crate::engine::store::records();
    let ground = Ground {
        spaces: &spaces,
        threads: &threads,
        data: real(&crate::engine::data_dir()),
        scratch: scratch_dir(),
        drafts: real(&crate::domain::drafts::dir()),
    };

    of(thread, template, &ground)
}

/// The walls of THREAD on POLICY, built from INPUTS, and its space's git identity
/// (`space_remotes::sandbox_config`: 0 token, 0 key path).
pub(super) fn attach(thread: Option<&Thread>, inputs: &super::policy::Inputs, policy: &mut Policy) {
    policy
        .git_config
        .extend(crate::engine::space_remotes::thread_config(thread));

    let walls = of_thread(thread, inputs.access.template());
    if walls.hide.is_empty() {
        return;
    }

    apply(&walls, &keep(inputs), policy);
}

/// The walls of a job of codehead's own in DIR (a check, a side job, a commit hook) of THREAD
/// (`job_thread`): the thread's, the job's dir and the thread's checkouts read inside them (a
/// side job writes only its answer file).
pub(super) fn of_job(dir: &Path, thread: Option<&Thread>) -> Walls {
    let Some(thread) = thread else {
        return Walls::default();
    };

    let mut walls = of_thread(Some(thread), Template::Read);
    if walls.hide.is_empty() {
        return walls;
    }

    let dir = real(dir);
    let own = own_paths(thread)
        .into_iter()
        .chain(crate::domain::threads::repo_root(&dir))
        .chain([dir]);

    walls.show.extend(own.map(|path| (path, Level::Read)));

    walls
}

/// The thread of a job in DIR: the record with a checkout holding DIR, else 1 of DIR's space
/// (a repo the owner opened). None: 0 space here.
pub(crate) fn job_thread(dir: &Path) -> Option<Thread> {
    let dir = real(dir);
    let records = crate::engine::store::records();
    let record = records
        .into_iter()
        .find(|thread| checkout_dirs(thread).iter().any(|checkout| dir.starts_with(checkout)));
    if record.is_some() {
        return record;
    }

    let spaces = crate::domain::spaces::load(&crate::domain::spaces::dir()).unwrap_or_default();
    let space = crate::domain::spaces::of_dir(&spaces, &dir)?;

    // an id of its own: an empty one would name the whole threads dir as its record dir
    Some(Thread {
        id: "job".to_string(),
        dir: dir.display().to_string(),
        space: Some(space.id.clone()),
        ..Thread::default()
    })
}

/// What INPUTS' thread writes as its own, inside a wall too: its checkouts, git dirs, harness
/// state, repos, the worktrees dirs of its repos.
pub(super) fn keep(inputs: &super::policy::Inputs) -> Vec<PathBuf> {
    let repos = super::policy::own_repos(inputs);

    inputs
        .checkouts
        .iter()
        .chain(&inputs.git_dirs)
        .chain(&inputs.state)
        .cloned()
        .chain(
            repos
                .iter()
                .filter_map(|repo| repo.file_name())
                .map(|name| inputs.worktrees.join(name)),
        )
        .chain(repos.iter().cloned())
        .collect()
}

/// WALLS on POLICY: a path inside a wall leaves it (bwrap binds a read or protect path again
/// inside a hidden dir), unless KEEP or a shown path holds it at the wall's depth or deeper.
pub(super) fn apply(walls: &Walls, keep: &[PathBuf], policy: &mut Policy) {
    if walls.hide.is_empty() {
        return;
    }

    let hidden: Vec<PathBuf> = walls.hide.iter().map(|path| real(path)).collect();
    let kept: Vec<PathBuf> = keep
        .iter()
        .chain(walls.show.iter().map(|(path, _)| path))
        .map(|path| real(path))
        .collect();
    let reached = |path: &PathBuf| reaches(&real(path), &hidden, &kept);

    for list in [
        &mut policy.write,
        &mut policy.read,
        &mut policy.protect,
        &mut policy.layered,
    ] {
        list.retain(reached);
    }

    // a shown path the policy writes already (a peer worktree of the own repo) stays written
    let written: Vec<PathBuf> = policy
        .write
        .iter()
        .chain(&policy.layered)
        .map(|path| real(path))
        .collect();

    policy.hide.extend(walls.hide.iter().cloned());

    for (path, level) in walls.show.iter().filter(|(path, _)| !written.contains(&real(path))) {
        match level {
            Level::Write => policy.write.push(path.clone()),
            Level::Read => policy.read.push(path.clone()),
            Level::Hidden => policy.hide.push(path.clone()),
        }
    }

    policy.patterns.extend(walls.patterns.iter().cloned());
}

/// ACCESS less its grants into WALLS, and the grants it lost. A hidden rule stays.
pub(crate) fn walled_grants(access: &Access, walls: &Walls) -> (Access, Vec<crate::domain::sandbox_access::Rule>) {
    let hidden: Vec<PathBuf> = walls.hide.iter().map(|path| real(path)).collect();
    let shown: Vec<PathBuf> = walls.show.iter().map(|(path, _)| real(path)).collect();
    let (dropped, kept) = access
        .rules
        .iter()
        .cloned()
        .partition(|rule| rule.level != Level::Hidden && !reaches(&real(&rule.path), &hidden, &shown));

    (
        Access {
            rules: kept,
            ..access.clone()
        },
        dropped,
    )
}

/// The note on the thread of DROPPED grants: their paths only, 0 other folder of a space.
pub(crate) fn dropped_note(dropped: &[crate::domain::sandbox_access::Rule]) -> String {
    let grants: Vec<String> = dropped
        .iter()
        .map(|rule| format!("{} {}", rule.path.display(), rule.level.name()))
        .collect();

    format!(
        "access dropped: {}. A thread of a space never reaches another space's folders",
        grants.join(", ")
    )
}

/// THREAD with its grants into another space's folders dropped, at its host's start: its record
/// changed, a note on its chat. 0 such grant: as is.
pub(crate) fn drop_walled_grants(thread: Thread) -> Thread {
    let walls = of_thread(Some(&thread), Template::Read);
    let (access, dropped) = walled_grants(&thread.access, &walls);
    if dropped.is_empty() {
        return thread;
    }

    let Ok(updated) = crate::engine::store::update(&thread.id, |stored| stored.access = access) else {
        return thread;
    };

    let note = crate::engine::store::Kind::Error {
        message: dropped_note(&dropped),
    };

    let _ = crate::engine::store::append(&thread.id, &crate::engine::store::Event::new(None, note));

    updated
}

/// Wall 7: with SPACES (2+) an agent of THREAD that runs 0 sandbox (OFF: the thread's tier or
/// the agent's file) starts only once the owner let it out for THREAD (`>sandbox`).
pub(crate) fn refusal(
    agent: &crate::engine::roster::Agent,
    thread: &Thread,
    off: bool,
    spaces: usize,
) -> Result<(), String> {
    let unsandboxed = off || agent.sandbox.as_deref() == Some("off");
    if thread.space.is_some() && spaces >= 2 && unsandboxed && !thread.outside_sandbox(&agent.name) {
        return Err(REFUSAL.to_string());
    }

    Ok(())
}

/// PATH stays in reach: 0 wall of HIDDEN holds it, or 1 of KEPT holds it at the depth of its
/// deepest wall or deeper.
fn reaches(path: &Path, hidden: &[PathBuf], kept: &[PathBuf]) -> bool {
    let Some(wall) = hidden
        .iter()
        .filter(|wall| path.starts_with(wall))
        .map(|wall| wall.components().count())
        .max()
    else {
        return true;
    };

    kept.iter()
        .any(|dir| path.starts_with(dir) && dir.components().count() >= wall)
}

/// What the sandbox shows inside HIDE: the own ROOTS nested in another space's (the longest
/// folder wins), what every sandbox reads, the records and checkouts of the space's threads.
fn shown(
    thread: &Thread,
    template: Template,
    ground: &Ground,
    roots: &[PathBuf],
    hide: &[PathBuf],
) -> Vec<(PathBuf, Level)> {
    let level = if template == Template::Open {
        Level::Write
    } else {
        Level::Read
    };

    let mut show: Vec<(PathBuf, Level)> = roots
        .iter()
        .filter(|root| hide.iter().any(|wall| root.starts_with(wall) && *root != wall))
        .map(|root| (root.clone(), level))
        .collect();

    show.extend(SHARED.map(|name| (ground.data.join(name), Level::Read)));

    let mates = ground.threads.iter().filter(|other| mates(thread, other));

    for mate in mates.chain([thread]) {
        show.extend(
            records(&ground.data, &mate.id)
                .into_iter()
                .map(|path| (path, Level::Read)),
        );

        // the own checkouts: written as the thread's (`policy::build`); `private` hides the others'
        if mate.id == thread.id || template == Template::Private {
            continue;
        }

        show.extend(
            checkout_dirs(mate)
                .into_iter()
                .filter(|dir| dir.starts_with(&ground.data))
                .map(|dir| (dir, level)),
        );
    }

    show.sort_by(|left, right| left.0.cmp(&right.0));
    show.dedup();

    show
}

/// What the data dir keeps of thread ID: its record dir, its host's log, its pasted files.
fn records(data: &Path, id: &str) -> [PathBuf; 3] {
    [
        data.join("threads").join(id),
        data.join("logs").join(format!("host-{id}.log")),
        data.join("paste").join(id),
    ]
}

/// OTHER is in THREAD's space, or in its family (a sub-thread, its parent, a sibling).
fn mates(thread: &Thread, other: &Thread) -> bool {
    let family = |record: &Thread| record.of.clone().unwrap_or_else(|| record.id.clone());

    other.space == thread.space || family(other) == family(thread)
}

/// The checkouts of the threads of another space (not THREAD's family), and their repos.
fn foreign(thread: &Thread, threads: &[Thread]) -> Vec<PathBuf> {
    threads
        .iter()
        .filter(|other| other.space.is_some() && !mates(thread, other))
        .flat_map(own_paths)
        .collect()
}

/// THREAD's checkouts and their repos.
fn own_paths(thread: &Thread) -> Vec<PathBuf> {
    let dirs = checkout_dirs(thread);
    let repos: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
        .collect();

    dirs.into_iter().chain(repos).map(|dir| real(&dir)).collect()
}

fn checkout_dirs(thread: &Thread) -> Vec<PathBuf> {
    thread
        .all_checkouts()
        .into_iter()
        .map(|checkout| real(Path::new(&checkout.dir)))
        .collect()
}

/// The folders of SPACE, expanded.
fn roots(space: &Space) -> Vec<PathBuf> {
    space
        .roots
        .iter()
        .map(|root| real(&crate::infra::config::expand(root)))
        .collect()
}

/// The scratchpad dirs in SCRATCH of CLOSED folders, not of an OPEN one inside them (bwrap: 0
/// regex; a dir Claude makes after the start stays in reach there).
fn scratch_dirs(scratch: &Path, closed: &[PathBuf], open: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(scratch) else {
        return Vec::new();
    };

    let closed = names(closed);
    let open = names(open);

    let longest = |name: &str, prefixes: &[String]| {
        prefixes
            .iter()
            .filter(|prefix| name == prefix.as_str() || name.starts_with(&format!("{prefix}-")))
            .map(String::len)
            .max()
    };

    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();

            longest(&name, &closed) > longest(&name, &open)
        })
        .map(|entry| entry.path())
        .collect()
}

/// Seatbelt's regexes: the scratchpads of CLOSED folders hidden, of OPEN ones written, the
/// longer name last (in a profile the last match wins). The threads dir of DATA lists its ids
/// (`store::all`: the MCP server's thread search); each record dir stays hidden.
fn patterns(scratch: &Path, data: &Path, closed: &[PathBuf], open: &[PathBuf]) -> Vec<(Rule, String)> {
    let mut named: Vec<(Rule, String)> = names(closed)
        .into_iter()
        .map(|name| (Rule::Hide, name))
        .chain(names(open).into_iter().map(|name| (Rule::Write, name)))
        .collect();

    named.sort_by_key(|(rule, name)| (name.len(), *rule));
    named.dedup();

    let scratch = escape(&scratch.display().to_string());
    let mut patterns: Vec<(Rule, String)> = named
        .into_iter()
        .map(|(rule, name)| (rule, format!("^{scratch}/{name}(-|/|$)")))
        .collect();

    patterns.push((
        Rule::Read,
        format!("^{}$", escape(&data.join("threads").display().to_string())),
    ));

    patterns
}

/// The scratchpad dir names of FOLDERS: letters and digits, each other char `-` (0 regex char).
fn names(folders: &[PathBuf]) -> Vec<String> {
    folders
        .iter()
        .map(|folder| crate::infra::claude::project_name(folder))
        .collect()
}

/// PATH as a regex literal.
fn escape(path: &str) -> String {
    path.chars().fold(String::new(), |mut out, letter| {
        if ".^$*+?()[]{}|\\".contains(letter) {
            out.push('\\');
        }

        out.push(letter);
        out
    })
}

/// Claude Code's scratchpad dir of this user.
fn scratch_dir() -> PathBuf {
    // SAFETY: getuid has 0 failure modes.
    let uid = unsafe { libc::getuid() };

    // temp dir: Claude Code's own, named by uid; the walls only read its entries
    real(Path::new("/tmp")).join(format!("claude-{uid}"))
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
#[path = "sandbox_walls_tests.rs"]
mod tests;
