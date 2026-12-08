//! `codehead density [--check] [PATH …]`: the check on whole files (every line counts as added),
//! for code that was there before the agents. Files: git's tracked and untracked files below
//! the PATHs (the current dir without PATH), ignored files left out.

use std::path::Path;

use super::{fix, linted, own_linters, scan};

pub(crate) fn main(args: &[String]) -> ! {
    let check = args.iter().any(|arg| arg == "--check");
    let paths: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--check")
        .collect();
    let dir = Path::new(".");
    let mut list = vec!["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--"];

    list.extend(&paths);

    let files = crate::infra::git::run(dir, &list, None, None).unwrap_or_else(|error| {
        eprintln!("density: {error}");
        std::process::exit(2)
    });

    let linters = own_linters(dir);
    let mut total = 0;

    for path in files
        .split('\0')
        .filter(|path| !path.is_empty() && !linted(path, &linters))
    {
        total += run_file(path, check);
    }

    let verb = if check { "missing" } else { "inserted" };

    println!("density: {total} blank lines {verb}");

    std::process::exit(i32::from(check && total > 0))
}

/// The blank lines PATH lacks, printed (CHECK) or written into it.
fn run_file(path: &str, check: bool) -> usize {
    let Ok(text) = std::fs::read_to_string(path) else {
        return 0;
    };

    let Some(findings) = scan(path, &text, |_| true) else {
        return 0;
    };

    if findings.is_empty() {
        return 0;
    }

    if check {
        for finding in &findings {
            println!("{path}:{}: blank line {}", finding.line + 1, finding.rule.about());
        }
    } else if let Err(error) = std::fs::write(path, fix(&text, &findings)) {
        eprintln!("density: {path}: {error}");
        return 0;
    }

    findings.len()
}
