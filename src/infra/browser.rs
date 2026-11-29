//! Links open in the owner's browser: web and mail links only. An agent's message can hold any
//! link (`[src/main.rs](smb://…)`, a custom handler, a `.desktop` file): the label hides the
//! target, the handler runs a program.

/// Schemes a click opens.
const SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

/// URL may open: a web or mail link, 0 option-like start.
pub(crate) fn openable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();

    !url.starts_with('-') && SCHEMES.iter().any(|scheme| lower.starts_with(scheme))
}

/// URL in the browser (tests, tutorial: 0 browser). False: refused (`openable`).
pub(crate) fn open_url(url: &str) -> bool {
    if !openable(url) {
        return false;
    }

    if cfg!(test) || crate::infra::tutorial::active().is_some() {
        return true;
    }

    let bin = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(bin)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    true
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
