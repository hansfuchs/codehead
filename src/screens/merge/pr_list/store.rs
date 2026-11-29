use super::filters::Filters;
use super::{Entry, HashMap, Item, Link, Meta, PathBuf, Value, gh, json};
use crate::infra::gh::{Listing, absorb};
use crate::infra::glab;

/// Pages of 100 PRs read.
pub(super) const PAGES: usize = 5;

pub(super) fn dir() -> PathBuf {
    crate::engine::data_dir().join("prs")
}

/// PR → its thread: the remembered lists, then the threads' checkouts on the PR's branch.
pub(super) fn link(items: &[Item]) -> Vec<Option<Link>> {
    let threads: Vec<crate::engine::store::Thread> = crate::engine::store::all()
        .into_iter()
        .filter(|thread| thread.state != "archived" && thread.state != "deleted")
        .collect();
    let remembered: Value = std::fs::read(dir().join("threads.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({}));
    let mut by_pr: HashMap<String, &crate::engine::store::Thread> = HashMap::new();

    for thread in &threads {
        for key in remembered[&thread.id]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            by_pr.entry(key.to_string()).or_insert(thread);
        }
    }

    // (repo, branch) of every checkout: 1 git call per dir
    let mut repo_of: HashMap<String, Option<String>> = HashMap::new();
    let mut by_branch: HashMap<(String, String), &crate::engine::store::Thread> = HashMap::new();

    for thread in &threads {
        index_checkouts(&mut repo_of, &mut by_branch, thread);
    }

    items
        .iter()
        .map(|item| {
            let thread = by_pr
                .get(&item.pr.key())
                .or_else(|| by_branch.get(&(item.pr.repo.clone(), item.head.clone())))?;

            Some(Link {
                id: thread.id.clone(),
                title: thread.title.clone(),
                dir: thread.work_dir(),
            })
        })
        .collect()
}

pub(super) fn index_checkouts<'threads>(
    repo_of: &mut HashMap<String, Option<String>>,
    by_branch: &mut HashMap<(String, String), &'threads crate::engine::store::Thread>,
    thread: &'threads crate::engine::store::Thread,
) {
    for checkout in thread.all_checkouts() {
        let Some(branch) = checkout.branch.clone() else {
            continue;
        };

        let repo = repo_of
            .entry(checkout.dir.clone())
            .or_insert_with(|| gh::repo_of_dir(std::path::Path::new(&checkout.dir)))
            .clone();

        if let Some(repo) = repo {
            by_branch.entry((repo, branch)).or_insert(thread);
        }
    }
}

/// A provider's read into ALL: a PR once, the viewers, orgs and providers joined.
fn join(all: &mut Listing, more: Listing) {
    absorb(&mut all.items, more.items, false);
    all.me.extend(more.me);
    all.orgs.extend(more.orgs);
    all.providers.extend(more.providers);
    all.blocked.extend(more.blocked);
}

fn entries_of(listing: Listing, links: Vec<Option<Link>>) -> (Vec<Entry>, Meta) {
    let meta = Meta {
        me: listing.me,
        orgs: listing.orgs,
        both: listing.providers.len() > 1,
        blocked: listing.blocked,
    };
    let entries = listing
        .items
        .into_iter()
        .zip(links)
        .map(|(item, thread)| Entry { item, thread })
        .collect();

    (entries, meta)
}

/// GitHub, and GitLab when glab is logged in. Err: 0 provider answered.
pub(super) fn load() -> Result<(Vec<Entry>, Meta), String> {
    let reads = [Some(gh::listing(PAGES)), glab::connected().then(glab::listing)];
    let mut all = Listing::default();
    let mut failed = None;

    for read in reads.into_iter().flatten() {
        match read {
            Ok(listing) => join(&mut all, listing),
            Err(error) => failed = Some(error),
        }
    }

    if all.providers.is_empty() {
        return Err(failed.unwrap_or_else(|| "0 provider".into()));
    }

    let _ = std::fs::create_dir_all(dir());

    if let Ok(bytes) = serde_json::to_vec(&all) {
        let _ = crate::engine::write_atomic(&dir().join("all.json"), &bytes);
    }

    let links = link(&all.items);

    Ok(entries_of(all, links))
}

pub(super) fn cached() -> (Vec<Entry>, Meta) {
    let listing: Listing = std::fs::read(dir().join("all.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let links = vec![None; listing.items.len()];

    entries_of(listing, links)
}

/// The filter picks of the last run.
pub(super) fn saved_filters() -> Filters {
    std::fs::read(dir().join("filters.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(super) fn save_filters(filters: &Filters) {
    let _ = std::fs::create_dir_all(dir());

    if let Ok(bytes) = serde_json::to_vec(filters) {
        let _ = crate::engine::write_atomic(&dir().join("filters.json"), &bytes);
    }
}
