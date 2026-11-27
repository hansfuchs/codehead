//! `paths` patterns of `bench.toml`: `**` = any dirs, `*` = any chars but `/`, `?` = 1 char
//! but `/`. A pattern with 0 `/` matches the file name in any dir (`*.go`).

/// PATH (repo-relative, `/`-separated) matches PATTERN.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim().trim_start_matches("./");

    if pattern.is_empty() {
        return false;
    }

    if !pattern.contains('/') {
        let name = path.rsplit('/').next().unwrap_or(path);

        return walk(pattern.as_bytes(), name.as_bytes());
    }

    walk(pattern.as_bytes(), path.as_bytes())
}

/// PATH matches any of PATTERNS.
pub(crate) fn any(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|pattern| matches(pattern, path))
}

fn walk(pattern: &[u8], path: &[u8]) -> bool {
    match pattern {
        [] => path.is_empty(),
        [b'*', b'*', b'/', rest @ ..] => deep(rest, path),
        [b'*', b'*'] => true,
        [b'*', rest @ ..] => star(rest, path),
        [b'?', rest @ ..] => path.first().is_some_and(|byte| *byte != b'/') && walk(rest, &path[1..]),
        [byte, rest @ ..] => path.first() == Some(byte) && walk(rest, &path[1..]),
    }
}

/// `**/` REST: REST at PATH or after any `/` in it.
fn deep(rest: &[u8], path: &[u8]) -> bool {
    if walk(rest, path) {
        return true;
    }

    path.iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'/')
        .any(|(i, _)| walk(rest, &path[i + 1..]))
}

/// `*` REST: REST after 0..n chars of PATH, never past a `/`.
fn star(rest: &[u8], path: &[u8]) -> bool {
    for i in 0..=path.len() {
        if walk(rest, &path[i..]) {
            return true;
        }

        if path.get(i) == Some(&b'/') {
            return false;
        }
    }

    false
}

#[cfg(test)]
#[path = "bench_glob_tests.rs"]
mod tests;
