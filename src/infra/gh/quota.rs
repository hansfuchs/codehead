//! GitHub's GraphQL quota (points per hour, shared by every gh call of the account) as its
//! answers report it, and 1 log line per gh call (`<data>/logs/gh.log`: what each read costs).
//! A quota that runs low stretches every background poll: the owner's own gh keeps its share.

use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;

use super::{Value, iso};

/// The fields every GraphQL query asks along (0 extra cost).
pub(super) const RATE_LIMIT: &str = "rateLimit{cost remaining limit resetAt} ";

/// The log starts over past this size (the last one stays as `gh.log.1`).
const LOG_MAX: u64 = 512 << 10;

/// The quota of the last GraphQL answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Quota {
    pub remaining: u64,
    pub limit: u64,
    /// Unix seconds: the quota is full again.
    pub reset: u64,
}

static LAST: Mutex<Option<Quota>> = Mutex::new(None);

fn now_secs() -> u64 {
    crate::engine::now_ms() / 1000
}

/// QUERY with the quota fields: a query (not a mutation) gets them as its 1st field.
pub(super) fn with_rate_limit(query: &str) -> String {
    match query.find('{') {
        Some(at) if query.trim_start().starts_with("query") => {
            format!("{}{RATE_LIMIT}{}", &query[..=at], &query[at + 1..])
        }
        _ => query.to_string(),
    }
}

/// The `rateLimit` of an answer's DATA in: the quota kept, the cost of the call.
pub(super) fn note(data: &Value) -> Option<u64> {
    let rate = &data["rateLimit"];
    let quota = Quota {
        remaining: rate["remaining"].as_u64()?,
        limit: rate["limit"].as_u64()?,
        reset: iso(rate["resetAt"].as_str().unwrap_or_default()),
    };

    if let Ok(mut last) = LAST.lock() {
        *last = Some(quota);
    }

    rate["cost"].as_u64()
}

/// The quota now (None: 0 answer yet, or its hour is over).
pub(crate) fn quota() -> Option<Quota> {
    let last = LAST.lock().ok().and_then(|last| *last)?;

    (last.reset > now_secs()).then_some(last)
}

/// How much longer a background poll waits with QUOTA left: x1 above 30 %, x4 above 10 %, x20
/// below.
pub(super) fn factor(quota: Option<Quota>) -> u32 {
    let Some(quota) = quota.filter(|quota| quota.limit > 0) else {
        return 1;
    };

    match quota.remaining * 100 / quota.limit {
        30.. => 1,
        10.. => 4,
        _ => 20,
    }
}

/// EVERY of a background poll, stretched while the quota runs low.
pub(crate) fn stretch(every: Duration) -> Duration {
    every * factor(quota())
}

/// The quota, when it runs low: `GitHub quota 420 / 5000 until 14:05`. None: plenty left.
pub(crate) fn warning() -> Option<String> {
    let quota = quota().filter(|quota| factor(Some(*quota)) > 1)?;
    let minutes = quota.reset.saturating_sub(now_secs()).div_ceil(60);

    Some(format!(
        "GitHub quota {} / {}: full in {minutes} min",
        quota.remaining, quota.limit
    ))
}

/// 1 line per gh call: `<unix ms> <took ms> ok|fail <cost> <what>`.
pub(super) fn log(what: &str, took: Duration, ok: bool, cost: Option<u64>) {
    if super::test_offline() {
        return;
    }

    let dir = crate::engine::data_dir().join("logs");
    let path = dir.join("gh.log");

    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LOG_MAX) {
        let _ = std::fs::rename(&path, dir.join("gh.log.1"));
    }

    let line = format!(
        "{} {} {} {} {what}\n",
        crate::engine::now_ms(),
        took.as_millis(),
        if ok { "ok" } else { "fail" },
        cost.map_or_else(|| "-".to_string(), |cost| cost.to_string()),
    );
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);

    if let Ok(mut file) = file {
        let _ = file.write_all(line.as_bytes());
    }
}

/// A GraphQL QUERY in the log: its 1st field after the quota (`search`, `repository`, …), max. 60
/// chars.
pub(super) fn query_label(query: &str) -> String {
    let body = query.split_once('{').map_or(query, |(_, body)| body);
    let body = body.strip_prefix(RATE_LIMIT).unwrap_or(body);

    format!("graphql {}", body.chars().take(60).collect::<String>())
}

#[cfg(test)]
#[path = "gh_quota_tests.rs"]
mod tests;
