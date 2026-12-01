//! The PR list again after a full read: only the PRs updated since the last read, in 1 GraphQL
//! call of a few points, merged into the last list. A full read (`list::listing`, ~10 calls)
//! only every `FULL_EVERY` (`RETRY_FULL` after a full read with a failed search), or when more
//! PRs changed than 1 page holds.

use super::list::{FIELDS, Listing, Part, listing, parse_items};
use super::requests::graphql;
use super::{Item, Value, json};

/// A full read this long after the last one: PRs that left every search leave the list.
pub(super) const FULL_EVERY: u64 = 30 * 60;

/// A full read with a failed search: the next full read this long after it, refreshes until
/// then. A full read at each poll (2 min) would cost ~10 calls each, and GitHub's slow search
/// fails again.
pub(super) const RETRY_FULL: u64 = 5 * 60;

/// PRs per search of a refresh: more changed → a full read.
const PAGE: u64 = 25;

/// GitHub's search index lags behind its PRs: a refresh asks from this long before the last read.
const LAG: u64 = 120;

fn now_secs() -> u64 {
    crate::engine::now_ms() / 1000
}

/// The list of GitHub from BASE (the last list read, None: 0 cache): BASE with the PRs updated
/// since, or a full read (`FULL_EVERY`; PART gets each search's PRs as it ends). A refresh that
/// fails: BASE with its error.
pub(crate) fn listing_from(base: Option<Listing>, pages: usize, part: Part) -> Result<Listing, String> {
    let now = now_secs();

    let Some(base) = base.filter(|base| refreshable(base, now)) else {
        return full(pages, now, part);
    };

    match since(&base, now) {
        Ok(Some(listing)) => Ok(listing),
        Ok(None) => full(pages, now, part),
        Err(error) => Ok(Listing {
            failed: vec![error],
            ..base
        }),
    }
}

/// The next read of BASE (the last list read, None: 0 cache) is a full read.
pub(crate) fn full_due(base: Option<&Listing>) -> bool {
    base.is_none_or(|base| !refreshable(base, now_secs()))
}

/// BASE came from a full read less than `FULL_EVERY` ago.
pub(super) fn refreshable(base: &Listing, now: u64) -> bool {
    !base.me.is_empty() && base.full_at > 0 && now.saturating_sub(base.full_at) < FULL_EVERY
}

fn full(pages: usize, now: u64, part: Part) -> Result<Listing, String> {
    let mut read = listing(pages, part)?;

    read.read_at = now;
    read.full_at = full_at(read.failed.is_empty(), now);

    Ok(read)
}

/// The `full_at` of a full read at NOW: a failed search (CLEAN false) dates it back, the next
/// full read comes `RETRY_FULL` after NOW and brings the missing PRs.
pub(super) fn full_at(clean: bool, now: u64) -> u64 {
    if clean {
        return now;
    }

    now.saturating_sub(FULL_EVERY - RETRY_FULL).max(1)
}

/// The searches of a refresh (text, its PRs involve the viewer): `involves:` holds the viewer's
/// own PRs too; 1 per space.
pub(super) fn recent_searches(login: &str, orgs: &[String], from: &str) -> Vec<(String, bool)> {
    let mut out = vec![(format!("involves:@me is:pr updated:>={from}"), true)];

    for space in std::iter::once(login).chain(orgs.iter().map(String::as_str)) {
        out.push((format!("user:{space} is:pr updated:>={from}"), false));
    }

    out
}

/// 1 query with COUNT searches: `s<i>` for the text in `$q<i>`.
pub(super) fn recent_query(count: usize) -> String {
    let params: Vec<String> = (0..count).map(|i| format!("$q{i}:String!")).collect();

    let searches: Vec<String> = (0..count)
        .map(|i| {
            format!("s{i}:search(query:$q{i},type:ISSUE,first:{PAGE}){{issueCount nodes{{... on PullRequest{{{FIELDS}}}}}}} ")
        })
        .collect();

    format!("query({}){{{}}}", params.join(","), searches.concat())
}

/// BASE with the PRs updated since its read. None: a search found more than 1 page.
fn since(base: &Listing, now: u64) -> Result<Option<Listing>, String> {
    let from = iso_of(base.read_at.saturating_sub(LAG));
    let searches = recent_searches(&base.me[0], &base.orgs, &from);
    let names: Vec<String> = (0..searches.len()).map(|i| format!("q{i}")).collect();
    let vars: Vec<(&str, Value)> = names
        .iter()
        .zip(&searches)
        .map(|(name, (text, _))| (name.as_str(), json!(text)))
        .collect();
    let data = graphql(&recent_query(searches.len()), &vars)?;

    Ok(merged(base, &data, &searches, now))
}

/// BASE with the PRs of DATA's searches. None: a search found more than 1 page.
pub(super) fn merged(base: &Listing, data: &Value, searches: &[(String, bool)], now: u64) -> Option<Listing> {
    let mut items = base.items.clone();

    for (i, (_, involved)) in searches.iter().enumerate() {
        let found = &data[format!("s{i}").as_str()];

        if found["issueCount"].as_u64().unwrap_or(0) > PAGE {
            return None;
        }

        renew(&mut items, parse_items(found), *involved);
    }

    Some(Listing {
        items,
        read_at: now,
        failed: Vec::new(),
        ..base.clone()
    })
}

/// MORE into ITEMS: a PR already there takes its new read (INVOLVED stays set once set).
pub(super) fn renew(items: &mut Vec<Item>, more: Vec<Item>, involved: bool) {
    for mut item in more {
        item.involved |= involved;

        match items
            .iter_mut()
            .find(|old| old.provider == item.provider && old.pr == item.pr)
        {
            Some(old) => {
                item.involved |= old.involved;
                *old = item;
            }
            None => items.push(item),
        }
    }
}

/// Unix s → ISO 8601 UTC (`2026-11-19T19:00:41Z`): civil from days (H. Hinnant).
pub(super) fn iso_of(secs: u64) -> String {
    let days = (secs / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let rest = secs % 86_400;

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
#[path = "gh_refresh_tests.rs"]
mod tests;
