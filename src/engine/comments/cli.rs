//! `codehead comments`: long comments of files, or of lines added since a commit. Writes 0 bytes.

use std::path::{Path, PathBuf};

use super::turn::{History, Results, diff_findings, not_restored};
use super::{Edit, Finding, Repo, Unjudged, scan};

const USAGE: &str = "usage: codehead comments [--strict] [--since <rev>] [paths...]";

/// Prints `path:line: size` per long comment. Exit 1 with `--strict` and findings, 2 on errors.
pub(crate) fn main(args: &[String]) -> ! {
    let mut strict = false;
    let mut since = None;
    let mut paths = Vec::new();
    let mut args = args.iter().map(String::as_str);

    while let Some(arg) = args.next() {
        match arg {
            "--strict" => strict = true,
            "--since" => since = Some(args.next().unwrap_or_else(|| fail(USAGE))),
            "--" => paths.extend(args.by_ref()),
            flag if flag.starts_with('-') => fail(USAGE),
            path => paths.push(path),
        }
    }

    if let Some(missing) = paths.iter().find(|path| !Path::new(path).exists()) {
        fail(&format!("{missing}: no such file or directory"));
    }

    let dir = Path::new(".");
    let repo = Repo::read(&top(dir));

    let (found, unjudged) = match since {
        Some(rev) => since_rev(dir, rev, &paths, &repo),
        None => whole_files(dir, &files(dir, &["--cached"], &paths), &repo),
    };

    report(&found, &unjudged);

    std::process::exit(i32::from(strict && !found.is_empty()))
}

/// The top dir of DIR's repo, where its configs are.
fn top(dir: &Path) -> PathBuf {
    let top =
        crate::infra::git::run(dir, &["rev-parse", "--show-toplevel"], None, None).unwrap_or_else(|error| fail(&error));

    PathBuf::from(top.trim())
}

/// The lines added from REV to the worktree, untracked files whole.
fn since_rev(dir: &Path, rev: &str, paths: &[&str], repo: &Repo) -> Results {
    let mut args = vec!["diff", "-U0", "--no-renames", "--relative"];

    args.extend(crate::infra::git::OWN_DIFF);
    args.extend([rev, "--"]);
    args.extend(paths);

    let diff = crate::infra::git::run(dir, &args, None, None).unwrap_or_else(|error| fail(&error));
    let history = History { rev, until: None };
    let (mut found, mut unjudged) = diff_findings(dir, &diff, repo, usize::MAX, &|_| true);
    let (new_found, new_unjudged) = whole_files(dir, &files(dir, &[], paths), repo);

    not_restored(dir, &mut found, &history, None);
    found.extend(new_found);
    unjudged.extend(new_unjudged);

    (found, unjudged)
}

/// The files git lists (`--others` and FLAGS), below PATHS.
fn files(dir: &Path, flags: &[&str], paths: &[&str]) -> Vec<String> {
    let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard"];

    args.extend(flags);
    args.push("--");
    args.extend(paths);

    let list = crate::infra::git::run(dir, &args, None, None).unwrap_or_else(|error| fail(&error));

    list.split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every line of FILES counts as added.
fn whole_files(dir: &Path, files: &[String], repo: &Repo) -> Results {
    let mut found = Vec::new();
    let mut unjudged = Vec::new();

    for path in files {
        let mut budget = usize::MAX;

        let Some(text) = crate::infra::agent_files::read_text(dir, path) else {
            continue;
        };

        match scan(path, &text, &|_| Edit::Added, repo, &mut budget) {
            Ok(findings) => found.extend(findings.into_iter().map(|finding| (path.clone(), finding))),
            Err(why) => unjudged.push((path.clone(), why)),
        }
    }

    (found, unjudged)
}

fn report(found: &[(String, Finding)], unjudged: &[(String, Unjudged)]) {
    for (path, finding) in found {
        println!("{path}:{}: {}", finding.line + 1, finding.size());
    }

    for (path, _) in unjudged.iter().filter(|(_, why)| *why == Unjudged::Language) {
        eprintln!("{path}: not checked, 0 grammar for its language");
    }

    println!("comments: {} long", found.len());
}

fn fail(message: &str) -> ! {
    eprintln!("comments: {message}");
    std::process::exit(2)
}
