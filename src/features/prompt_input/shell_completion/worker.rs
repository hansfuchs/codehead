use super::{Arc, FISH_TIMEOUT, MAX, Path, Req, Res};

/// TEXT done: a space after it, unless it goes on (`dir/`, `--flag=`).
pub(super) fn done(text: &str) -> String {
    if text.ends_with('/') || text.ends_with('=') {
        text.to_string()
    } else {
        format!("{text} ")
    }
}

/// The worker's job.
pub(super) fn work(req: Req) -> Res {
    match req {
        Req::Fish(line, dir) => {
            let rows = fish_complete(&line, &dir);

            Res::Fish(line, dir, rows)
        }
        Req::History => Res::History(Arc::new(crate::features::prompt_input::history_search::shell_history())),
        Req::Commands => Res::Commands(Arc::new(path_commands())),
    }
}

/// fish's completions for LINE in DIR: (token, description). 0 fish: 0 rows. None: a timeout.
pub(super) fn fish_complete(line: &str, dir: &Path) -> Option<Vec<(String, String)>> {
    // in the checks' sandbox: fish's `make` completion runs the `$(shell …)` of a Makefile the agent wrote
    let mut command = crate::engine::checks::low_priority_in(dir, &[], "fish");

    command.args(["--no-config", "-c", "complete -C -- $argv[1]", line]);

    let Ok(out) = crate::infra::process::run(command, None, FISH_TIMEOUT) else {
        return Some(Vec::new());
    };
    if out.timed_out {
        return None;
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut seen = std::collections::HashSet::new();

    let rows = text
        .lines()
        .filter_map(|line| {
            let (token, description) = line.split_once('\t').unwrap_or((line, ""));

            (!token.is_empty() && seen.insert(token.to_string()))
                .then(|| (token.to_string(), description.trim().to_string()))
        })
        .take(MAX)
        .collect();

    Some(rows)
}

/// The executables on PATH, by name, once each.
pub(super) fn path_commands() -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;

    let mut commands: Vec<String> = std::env::var_os("PATH")
        .map_or_default(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .into_iter()
        .flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten())
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();

    commands.sort();
    commands.dedup();
    commands
}
