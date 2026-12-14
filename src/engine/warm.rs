//! Window warm-up: the new-thread view opens, a harness' short plan window (`five_hour`) is not
//! running yet → 1 tiny message on the harness' weakest model starts it. The owner writes the
//! task at their own pace; the window's clock already runs.
//!
//! "Not running": `limits.json` has 0 report of the window, or its reset time is past. 1 try per
//! usage key (a harness, or a harness on an account: `claude@work`) per [`GAP`] (every codehead
//! process: the mark sits in `limits.json`). The reply's limit reports go into `limits.json`:
//! the next check sees the new window.
//!
//! The watch ([`watch`]): every codehead process (the screen, each host) checks `limits.json`
//! every [`TICK`]. A window whose reset time passed [`DELAY`] ago: 1 trigger message starts the new
//! window. 1 process wins per window (the `_warm` mark under the file's lock). A harness without a
//! report (0 plan window, an API key): 0 trigger.

use std::process::Command;

use serde_json::Value;

/// The short window of the plans.
const WINDOW: &str = "five_hour";
/// Min. seconds between 2 tries per harness.
const GAP: u64 = 600;
/// Seconds after a window's reset: the watch's trigger message.
const DELAY: u64 = 60;
/// The watch's tries end this long after its 1st chance (a trigger without a new report).
const GIVE_UP: u64 = 3600;
/// The watch reads `limits.json` this often.
const TICK: std::time::Duration = std::time::Duration::from_secs(15);

/// A short plan window to start: its usage key (`claude`, `claude@work`), its account.
struct Warm {
    key: String,
    account: Option<String>,
}

/// The windows that report to codehead: Claude Code's, on its own login and on each claude
/// account an active agent runs (signed in; installed only): 0 window started on an account
/// 0 agent uses. Codex reports its windows (app server `account/rateLimits/*`) only while a
/// codex agent runs: 0 warm-up message.
fn targets() -> Vec<Warm> {
    if !super::harnesses::get("claude").is_some_and(|harness| crate::infra::paths::on_path(harness.bin)) {
        return Vec::new();
    }

    let agents: Vec<super::roster::Agent> = super::roster::active()
        .into_iter()
        .filter(|agent| super::accounts::provider(&agent.harness) == Some("claude"))
        .collect();
    let mut used: Vec<String> = agents.iter().filter_map(|agent| agent.account.clone()).collect();

    // a space's claude subscription: the login its threads' claude agents run on (`login_for`)
    if !agents.is_empty() {
        used.extend(
            crate::domain::spaces::all()
                .into_iter()
                .flat_map(|space| space.subscriptions)
                .filter_map(|key| key.strip_prefix("claude@").map(str::to_string)),
        );
    }

    let accounts = super::accounts::names("claude")
        .into_iter()
        .filter(|name| used.contains(name) && super::accounts::signed_in("claude", name));

    std::iter::once(None)
        .chain(accounts.map(Some))
        .map(|account| Warm {
            key: super::accounts::key("claude", account.as_deref()),
            account,
        })
        .collect()
}

/// 1 message on the weakest model of WARM's login: 0 tools, 0 MCP servers, 0 settings (0 hooks),
/// 0 saved session. None: the account's login is gone.
fn command(warm: &Warm) -> Option<Command> {
    let mut command = Command::new("claude");

    command
        .args([
            "-p",
            "hi",
            "--model",
            "haiku",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
        ])
        .current_dir(super::data_dir());
    super::accounts::apply(&mut command, "claude", warm.account.as_deref(), false).ok()?;

    Some(command)
}

/// The window of HARNESS in the limits file LIMITS runs at NOW (unix s).
fn running(limits: &Value, harness: &str, now: u64) -> bool {
    limits[harness][WINDOW]["resets"]
        .as_u64()
        .is_some_and(|resets| resets > now)
}

/// A try of HARNESS at NOW is due: its window not running, its last try GAP+ ago.
fn due(limits: &Value, harness: &str, now: u64) -> bool {
    !running(limits, harness, now)
        && limits["_warm"][harness]
            .as_u64()
            .is_none_or(|last_try| now.saturating_sub(last_try) >= GAP)
}

/// The watch's trigger of HARNESS at NOW is due: its window reset DELAY+ ago, 0 trigger since
/// then (a trigger GAP+ ago that brought 0 new report: 1 more, up to `GIVE_UP`).
fn due_new(limits: &Value, harness: &str, now: u64) -> bool {
    let Some(resets) = limits[harness][WINDOW]["resets"].as_u64() else {
        return false;
    };

    let at = resets + DELAY;
    if now < at {
        return false;
    }

    // tries GAP apart while the last one is within GIVE_UP of the 1st chance
    limits["_warm"][harness]
        .as_u64()
        .is_none_or(|last_try| last_try < at || (now.saturating_sub(last_try) >= GAP && last_try < at + GIVE_UP))
}

/// The watch: a thread per process (once), every TICK the triggers that are due.
pub(crate) fn watch() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ON: AtomicBool = AtomicBool::new(false);

    if cfg!(test) || ON.swap(true, Ordering::Relaxed) {
        return;
    }

    std::thread::spawn(|| watch_loop());
}

fn watch_loop() -> ! {
    loop {
        std::thread::sleep(TICK);

        let Some(limits) = std::fs::read(super::data_dir().join("limits.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };

        let now = super::now_ms() / 1000;

        warm_due_windows(&limits, now);
    }
}

fn warm_due_windows(limits: &Value, now: u64) {
    // the roster and the accounts read only once a window of `limits.json` is due
    let any_due = limits
        .as_object()
        .is_some_and(|keys| keys.keys().any(|key| due_new(limits, key, now)));
    if !any_due {
        return;
    }

    for warm in targets().iter().filter(|warm| due_new(limits, &warm.key, now)) {
        if super::limits::claim_warm(&warm.key, now, |current| due_new(current, &warm.key, now)) {
            super::trace(&format!("warm: new {WINDOW} window of {}", warm.key));
            run(warm);
        }
    }
}

/// Start every short window that does not run (installed harnesses only), in the background.
pub(crate) fn warm() {
    if cfg!(test) {
        return;
    }

    std::thread::spawn(|| {
        let now = super::now_ms() / 1000;

        for warm in targets() {
            claim_due_window(now, &warm);
        }
    });
}

fn claim_due_window(now: u64, warm: &Warm) {
    if super::limits::claim_warm(&warm.key, now, |limits| due(limits, &warm.key, now)) {
        run(warm);
    }
}

/// A warm-up call's deadline.
const WARM_MAX: std::time::Duration = std::time::Duration::from_mins(2);

/// 1 message on WARM: its limit reports into `limits.json`.
fn run(warm: &Warm) {
    let Some(command) = command(warm) else {
        return;
    };

    // a stalled network never holds the warm thread for good
    let Ok(output) = crate::infra::process::run(command, None, WARM_MAX) else {
        return;
    };

    let mut parser = super::harness::Parser::default();

    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };

        for out in parser.line(&value) {
            record_warm_limits(warm, out);
        }
    }
}

fn record_warm_limits(warm: &Warm, out: super::harness::Out) {
    if let super::harness::Out::Limits(windows) = out {
        super::limits::record(&warm.key, &windows);
    }
}

#[cfg(test)]
#[path = "warm_tests.rs"]
mod tests;
