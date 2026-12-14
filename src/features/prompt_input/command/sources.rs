use super::{Item, MAX_FILES, Path, PathBuf, age, secs};

/// Skills of HARNESSES as items, by harness + name (the 1st on top). `/name` goes into the text
/// (Codex: `$name`).
pub(crate) fn skills(harnesses: &[String], cwd: &Path) -> Vec<Item> {
    let all = crate::infra::skills::load(harnesses, cwd);
    let many = all.iter().any(|skill| skill.harness != all[0].harness);

    all.into_iter()
        .enumerate()
        .map(|(i, skill)| {
            let sigil = if skill.harness == "codex" { '$' } else { '/' };

            let label = if many {
                format!("{} · {}", skill.name, skill.harness)
            } else {
                skill.name.clone()
            };

            Item {
                label,
                detail: skill.description.clone(),
                insert: format!("{sigil}{}", skill.name),
                time: i as u64,
                info: skill.description,
                ..Default::default()
            }
        })
        .collect()
}

/// Files of the git repo / worktree that holds CWD (tracked + untracked, ignored ones left out),
/// paths relative to its top dir. 0 git: the files below CWD. Oldest first.
pub(crate) fn files(cwd: &Path) -> Vec<Item> {
    let (ok, top, _) = crate::domain::threads::git(cwd, &["rev-parse", "--show-toplevel"]);
    let mut paths: Vec<(u64, String)> = Vec::new();

    if ok && !top.trim().is_empty() {
        let root = PathBuf::from(top.trim());
        let (_, out, _) =
            crate::domain::threads::git(&root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]);

        for rel in out.split('\0').filter(|path| !path.is_empty()) {
            push_existing_file(&mut paths, &root, rel);
        }
    } else {
        walk(cwd, cwd, 0, &mut paths);
    }

    paths.sort();
    paths.dedup_by(|left, right| left.1 == right.1);
    let skip = paths.len().saturating_sub(MAX_FILES);

    paths
        .into_iter()
        .skip(skip)
        .map(|(time, rel)| Item {
            detail: age(time),
            insert: rel.clone(),
            label: rel,
            time,
            info: String::new(),
            ..Default::default()
        })
        .collect()
}

fn push_existing_file(paths: &mut Vec<(u64, String)>, root: &Path, rel: &str) {
    // a deleted, not yet committed file: listed by git, gone on disk
    if let Ok(metadata) = std::fs::metadata(root.join(rel)) {
        paths.push((metadata.modified().map_or(0, secs), rel.to_string()));
    }
}

/// 0 git: files below DIR (hidden entries and build dirs left out, max. 6 levels).
pub(super) fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(u64, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };

    for entry in entries.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.')
            || matches!(
                name.as_str(),
                "node_modules" | "target" | "dist" | "build" | "__pycache__"
            )
        {
            continue;
        }

        let Ok(meta) = entry.metadata() else { continue };
        let path = entry.path();

        if meta.is_dir() {
            walk_child_directory(root, depth, out, &path);
        } else {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned();

            out.push((meta.modified().map_or(0, secs), rel));
        }
    }
}

fn walk_child_directory(root: &Path, depth: usize, out: &mut Vec<(u64, String)>, path: &Path) {
    if depth < 6 {
        walk(root, path, depth + 1, out);
    }
}

/// Notes of the notes root: shown relative, inserted as the full path. Oldest first.
pub(crate) fn notes(root: &Path) -> Vec<Item> {
    let loaded = crate::domain::notes::Notes::load(root);

    let mut items: Vec<Item> = loaded
        .files
        .iter()
        .map(|rel| {
            let time = secs(loaded.mtime(rel));

            Item {
                label: rel.clone(),
                detail: age(time),
                insert: loaded.abs(rel).display().to_string(),
                time,
                info: String::new(),
                ..Default::default()
            }
        })
        .collect();

    items.sort_by_key(|item| item.time);
    items
}

/// Local branches of the repo that holds CWD: oldest commit first, the latest last.
pub(super) fn branches(cwd: &Path) -> Vec<Item> {
    let (_, out, _) = crate::domain::threads::git(
        cwd,
        &[
            "for-each-ref",
            "--sort=committerdate",
            "--format=%(committerdate:unix) %(refname:short)",
            "refs/heads",
        ],
    );

    out.lines()
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(time, name)| {
            let time = time.parse().unwrap_or(0);

            Item {
                label: name.to_string(),
                detail: age(time),
                insert: name.to_string(),
                time,
                info: String::new(),
                ..Default::default()
            }
        })
        .collect()
}

/// The open GitHub issues of CWD's repo (`gh issue list`), newest last: `#12 title`, its body in
/// the box above the dropdown. 0 gh, 0 GitHub remote: 0 items.
pub(super) fn issues(cwd: &Path) -> Vec<Item> {
    let args = [
        "issue",
        "list",
        "--state",
        "open",
        "--limit",
        "100",
        "--json",
        "number,title,body,updatedAt",
    ];
    let Ok(out) = crate::infra::gh::in_dir(Some(cwd), &args, None) else {
        return Vec::new();
    };

    issue_items(&out)
}

/// `gh issue list --json number,title,body,updatedAt` as items, the most recent update last.
pub(super) fn issue_items(json: &str) -> Vec<Item> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();

    let mut items: Vec<Item> = list
        .iter()
        .filter_map(|issue| {
            let number = issue["number"].as_u64()?;
            let title = issue["title"].as_str().unwrap_or_default();
            let time = crate::infra::gh::iso(issue["updatedAt"].as_str().unwrap_or_default());

            Some(Item {
                label: format!("#{number} {title}"),
                detail: age(time),
                insert: format!("#{number} {title}"),
                time,
                info: issue["body"].as_str().unwrap_or_default().to_string(),
                ..Default::default()
            })
        })
        .collect();

    items.sort_by_key(|item| item.time);
    items
}

/// Every thread of every repo but the deleted ones. Oldest first.
/// The threads of SPACE and of 0 space (None: all).
pub(super) fn threads(space: Option<&str>) -> Vec<Item> {
    let mut all = crate::domain::threads::all_threads_lite();

    all.retain(|thread| crate::domain::spaces::meet(thread.space.as_deref(), space));
    thread_items(all)
}

/// THREADS as items: name (1st line of the title), its repo, its id; archived ones say so.
/// Deleted threads and threads with 0 title left out. Oldest first.
pub(super) fn thread_items(threads: Vec<crate::domain::threads::Thread>) -> Vec<Item> {
    let mut items: Vec<Item> = threads
        .into_iter()
        .filter(|thread| thread.state != "deleted" && !thread.title.trim().is_empty())
        .map(thread_item)
        .collect();

    items.sort_by_key(|item| item.time);
    items
}

fn thread_item(thread: crate::domain::threads::Thread) -> Item {
    let name = thread.title.lines().next().unwrap_or_default().trim().to_string();

    let place = thread
        .branch
        .clone()
        .or_else(|| {
            thread
                .dir
                .as_deref()
                .and_then(|dir| Path::new(dir).file_name())
                .map(|file_name| file_name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let archived = if thread.state == "archived" { "archived" } else { "" };

    let detail = [archived.to_string(), place, age(thread.updated)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");

    let group = crate::domain::threads::repo_of_thread(&thread).map_or_default(|repo| repo.display().to_string());

    Item {
        label: name.clone(),
        detail,
        insert: name,
        time: thread.updated,
        info: String::new(),
        group,
        id: thread.id,
    }
}

pub(super) struct CacheScope<'scope> {
    pub kind: super::Kind,
    pub cwd: &'scope Path,
    pub root: &'scope Path,
    pub harnesses: &'scope [String],
    pub space: Option<&'scope str>,
}

impl std::fmt::Display for CacheScope<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}:", self.kind)?;
        std::fmt::Debug::fmt(self.cwd, formatter)?;
        formatter.write_str(":")?;
        std::fmt::Debug::fmt(self.root, formatter)?;
        write!(formatter, ":{:?}", self.harnesses)?;

        // threads: a new snapshot name, older ones hold 0 repo per thread (1 repo, 0 menu)
        if self.kind == super::Kind::Threads {
            formatter.write_str(":repos")?;
            write!(formatter, ":{}", self.space.unwrap_or_default())?;
        }

        Ok(())
    }
}
