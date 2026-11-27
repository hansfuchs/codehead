//! The setup snapshot: `.codehead/setup` (or the repo's setup script) runs once per base
//! commit of a repo; the container and provider tiers keep its result and start the next thread
//! on the same base from it. Then only `.codehead/resume` runs (when there): the worktree is
//! new, the toolchains, packages and caches outside it are warm.
//!
//! - container: the setup runs in the container, `docker commit` keeps it as
//!   `codehead-setup:<key>`; the thread's harnesses start from that image (`setup_image`).
//! - provider: the relay asks the script for `OP=snapshot SNAPSHOT=<key>` after the setup;
//!   the next `spawn` of the same base gets `SNAPSHOT=<key>`. `<data>/snapshots.json` lists the
//!   keys each provider holds.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::engine::store::Thread;
use crate::infra::sandbox::{Tier, container};

/// The snapshot key of the checkout DIR: its repo, its base commit (the merge-base with the
/// forge's default branch, else HEAD). None: 0 commit.
pub(crate) fn key_of(dir: &Path) -> Option<String> {
    let git = |args: &[&str]| super::remote::git_in(dir, args).ok().filter(|out| !out.is_empty());
    let base = ["origin/HEAD", "origin/main", "origin/master"]
        .into_iter()
        .find_map(|upstream| git(&["merge-base", "HEAD", upstream]))
        .or_else(|| git(&["rev-parse", "HEAD"]))?;
    let repo = crate::domain::threads::repo_root(dir).unwrap_or_else(|| dir.to_path_buf());
    let short: String = base.chars().take(12).collect();

    Some(format!("{}-{short}", super::remote::repo_key(&repo)).to_ascii_lowercase())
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

/// The setup of THREAD for its tier (blocking, off the host loop): (label, ok, output). None: 0
/// setup script and 0 resume script.
pub(crate) fn run_setup(thread: &Thread) -> Option<(String, bool, String)> {
    let wt = PathBuf::from(thread.worktree.as_deref()?);

    // a box booted from a snapshot: only the resume script
    if super::remote::on_box() && thread.setup_image.is_some() {
        return run_resume(thread, &wt);
    }

    if super::remote::tier_of(Some(thread)) != Tier::Container {
        return crate::infra::worktree_setup::run_setup(thread);
    }

    Some(in_container(thread, &wt))
}

fn run_resume(thread: &Thread, wt: &Path) -> Option<(String, bool, String)> {
    let (argv, label, _) = crate::infra::worktree_setup::script(wt, "resume")?;
    let env = script_env(thread, wt);
    let (ok, out) = crate::infra::worktree_setup::run(&argv, wt, &env, std::time::Duration::from_mins(20));

    Some((label, ok, out))
}

fn script_env(thread: &Thread, wt: &Path) -> Vec<(String, String)> {
    crate::infra::worktree_setup::env(
        Path::new(&thread.dir),
        wt,
        &thread.id,
        thread.branch.as_deref().unwrap_or_default(),
        thread.port,
    )
}

/// The container tier's setup: from KEY's snapshot (resume only), else the setup in the
/// container of the repo's image, committed as the snapshot.
fn in_container(thread: &Thread, wt: &Path) -> (String, bool, String) {
    let failed = |why: String| ("container setup".to_string(), false, why);

    let Ok(engine) = container::engine() else {
        return failed("0 docker or podman on PATH".into());
    };

    let Some(key) = key_of(wt) else {
        return failed("0 commit: 0 snapshot key".into());
    };

    let tag = image_tag(&key);
    let env = script_env(thread, wt);

    let from_snapshot = container::has_image(&engine, &tag);
    let script = crate::infra::worktree_setup::script(wt, if from_snapshot { "resume" } else { "setup" });

    let image = if from_snapshot {
        Ok(tag.clone())
    } else {
        container::prepare(
            &engine,
            &container::source(wt, &crate::infra::config::container_image()),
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
    let result = container::run_script(&engine, &image, commit, (&argv, wt), &env);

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
