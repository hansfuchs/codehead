//! The setup snapshot: the setup runs once per base commit of a repo, the next thread on it starts from the result.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::engine::store::Thread;
use crate::infra::sandbox::{Tier, container};

/// The snapshot key of DIR: its repo, its merge-base with the default branch (else HEAD), its setup. None: 0 commit.
pub(crate) fn key_of(dir: &Path) -> Option<String> {
    let git = |args: &[&str]| super::remote::git_in(dir, args).ok().filter(|out| !out.is_empty());
    let base = ["origin/HEAD", "origin/main", "origin/master"]
        .into_iter()
        .find_map(|upstream| git(&["merge-base", "HEAD", upstream]))
        .or_else(|| git(&["rev-parse", "HEAD"]))?;
    let repo = crate::domain::threads::repo_root(dir).unwrap_or_else(|| dir.to_path_buf());
    let short: String = base.chars().take(12).collect();

    let setup = container::fnv(setup_of(dir).as_bytes()) & 0xffff_ffff;

    Some(format!("{}-{short}-{setup:08x}", super::remote::repo_key(&repo)).to_ascii_lowercase())
}

/// What a snapshot of DIR is made from: its image, its setup script.
/// shortcut: not the files a Dockerfile copies, hash them when a build context changes without its Dockerfile
fn setup_of(dir: &Path) -> String {
    let read = |name: &str| crate::infra::agent_files::read_text(dir, name);

    let image = match container::source(dir, &crate::infra::config::container_image()) {
        container::Source::Image(image) | container::Source::Default(image) => image,
        container::Source::Dockerfile { file, .. } => file
            .strip_prefix(dir)
            .ok()
            .and_then(|name| read(&name.to_string_lossy()))
            .unwrap_or_default(),
    };

    let script = crate::infra::worktree_setup::script(dir, "setup")
        .map_or_default(|(argv, label, _)| read(&label).unwrap_or_else(|| argv.join(" ")));

    format!("{image}\0{script}")
}

/// The image tag of KEY's container snapshot.
pub(crate) fn image_tag(key: &str) -> String {
    format!("codehead-setup:{key}")
}

fn registry_path() -> PathBuf {
    super::data_dir().join("snapshots.json")
}

fn registry() -> BTreeMap<String, Vec<String>> {
    std::fs::read(registry_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Provider NAME holds snapshot KEY.
pub(crate) fn has(name: &str, key: &str) -> bool {
    registry()
        .get(name)
        .is_some_and(|keys| keys.iter().any(|held| held == key))
}

/// Provider NAME holds snapshot KEY from now on.
pub(crate) fn record(name: &str, key: &str) {
    let mut all = registry();
    let keys = all.entry(name.to_string()).or_default();

    if !keys.iter().any(|held| held == key) {
        keys.push(key.to_string());
    }

    if let Ok(bytes) = serde_json::to_vec_pretty(&all) {
        let _ = super::write_atomic(&registry_path(), &bytes);
    }
}

/// The setup of THREAD (blocking, off the host loop): (label, ok, output). None: 0 setup and 0 resume script.
pub(crate) fn run_setup(thread: &Thread) -> Option<(String, bool, String)> {
    let checkout = PathBuf::from(thread.worktree.as_deref()?);

    // a box booted from a snapshot: only the resume script
    if super::remote::on_box() && thread.setup_image.is_some() {
        return run_resume(thread, &checkout);
    }

    if super::remote::tier_of(Some(thread)) != Tier::Container {
        return sandboxed_setup(thread, &checkout);
    }

    Some(in_container(thread, &checkout))
}

/// The setup script in the OS sandbox: it runs the repo's code before any agent turn. On but 0 OS sandbox: refused.
fn sandboxed_setup(thread: &Thread, checkout: &Path) -> Option<(String, bool, String)> {
    match super::sandbox::for_setup(checkout, Path::new(&thread.dir)) {
        Ok(None) => crate::infra::worktree_setup::run_setup(thread, &|program| std::process::Command::new(program)),
        Ok(Some((backend, policy))) => {
            let exe = super::build::agent_exe();
            let (label, ok, mut out) = crate::infra::worktree_setup::run_setup(thread, &|program| {
                crate::infra::sandbox::command(&backend, &policy, program, checkout, &exe)
            })?;

            let restored = crate::infra::worktree_setup::restore_emptied(Path::new(&thread.dir), checkout);

            if !restored.is_empty() {
                let _ = write!(
                    out,
                    "\ncodehead: the setup read {} hidden in its sandbox (copied empty; codehead's copy put back) · the setting setup_read lists what it may read",
                    restored.join(", ")
                );
            }

            Some((label, ok, out))
        }
        Err(why) => Some((
            "setup".into(),
            false,
            format!("0 OS sandbox for the setup script ({why}): run it in a terminal, or sandbox = \"off\""),
        )),
    }
}

fn run_resume(thread: &Thread, work_tree: &Path) -> Option<(String, bool, String)> {
    // after the agent wrote the worktree: the committed script of the main checkout
    let (argv, label, _) = crate::infra::worktree_setup::committed_script(
        Path::new(&thread.dir),
        // 0 recorded base: 0 resume (HEAD's branch may be one the agent moved)
        thread.base_commit.as_deref()?,
        "resume",
    )?;
    let env = script_env(thread, work_tree);
    let (ok, out) = crate::infra::worktree_setup::run(
        &argv,
        work_tree,
        &env,
        (std::time::Duration::from_mins(20), &|program| {
            std::process::Command::new(program)
        }),
    );

    Some((label, ok, out))
}

fn script_env(thread: &Thread, worktree: &Path) -> Vec<(String, String)> {
    crate::infra::worktree_setup::env(
        Path::new(&thread.dir),
        worktree,
        &thread.id,
        thread.branch.as_deref().unwrap_or_default(),
        thread.port,
    )
}

/// The container tier's setup: from KEY's snapshot (resume only), else a full setup, committed as the snapshot.
fn in_container(thread: &Thread, worktree: &Path) -> (String, bool, String) {
    let failed = |why: String| ("container setup".to_string(), false, why);

    let Ok(engine) = container::engine() else {
        return failed("0 docker or podman on PATH".into());
    };

    let Some(key) = key_of(worktree) else {
        return failed("0 commit: 0 snapshot key".into());
    };

    let tag = image_tag(&key);
    let env = script_env(thread, worktree);

    let from_snapshot = container::has_image(&engine, &tag);
    let script = crate::infra::worktree_setup::script(worktree, if from_snapshot { "resume" } else { "setup" });

    let image = if from_snapshot {
        Ok(tag.clone())
    } else {
        container::prepare(
            &engine,
            &container::source(worktree, &crate::infra::config::container_image()),
        )
    };

    let image = match image {
        Ok(image) => image,
        Err(error) => return failed(format!("image: {error}")),
    };

    let Some((argv, label, _)) = script else {
        let _ = super::store::update(&thread.id, |stored| stored.setup_image = Some(image.clone()));

        return ("container image".into(), true, image);
    };

    // from the snapshot: the resume runs, 0 commit
    let commit = (!from_snapshot).then_some(tag.as_str());
    let result = container::run_script(&engine, &image, commit, (&argv, worktree), &env);

    // a failed setup: 0 snapshot, the harnesses start from the image as it was
    let used = if result.is_ok() || from_snapshot {
        tag.clone()
    } else {
        image.clone()
    };

    let _ = super::store::update(&thread.id, |stored| stored.setup_image = Some(used));

    match result {
        Ok(out) => (label, true, out),
        Err(out) => (label, false, out),
    }
}

#[cfg(test)]
#[path = "setup_snapshot_tests.rs"]
mod tests;
