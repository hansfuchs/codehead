//! The images of an issue text: their links (Markdown, `<img>`), downloaded for the agent to
//! read. GitHub attachments with `gh`'s token, Linear uploads with the API key, GitLab uploads
//! over the API (GitLab 17.4+) with `glab`'s token.

use std::path::{Path, PathBuf};

use super::Kind;

/// Most images 1 issue downloads.
const MAX_IMAGES: usize = 10;

/// The image URLs in TEXT (`![alt](url)`, `<img src="url">`), in order, each once. A relative
/// URL (GitLab's `/uploads/…`) joins BASE (the issue's project URL).
pub(crate) fn links(text: &str, base: &str) -> Vec<String> {
    let markdown = regex::Regex::new(r#"!\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)"#).ok();
    let html = regex::Regex::new(r#"<img[^>]*\bsrc\s*=\s*["']([^"']+)["']"#).ok();

    let mut found: Vec<(usize, String)> = [markdown, html]
        .into_iter()
        .flatten()
        .flat_map(|pattern| {
            pattern
                .captures_iter(text)
                .filter_map(|captures| captures.get(1))
                .map(|url| (url.start(), url.as_str().to_string()))
                .collect::<Vec<_>>()
        })
        .collect();

    found.sort_by_key(|(at, _)| *at);

    let mut urls: Vec<String> = Vec::new();

    for (_, url) in found {
        let url = absolute(&url, base);

        if url.starts_with("http") && !urls.contains(&url) {
            urls.push(url);
        }
    }

    urls
}

fn absolute(url: &str, base: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") || base.is_empty() {
        return url.to_string();
    }

    format!("{}/{}", base.trim_end_matches('/'), url.trim_start_matches('/'))
}

/// URLS into DEST (made if missing) as `image-<n>.<ext>`: (url, file) per downloaded image.
/// KIND picks the auth header; REPO: the checkout `gh` / `glab` read their token in; BASE: the
/// issue's project URL (GitLab: the only host its token goes to).
pub(crate) fn download(kind: Kind, repo: &Path, base: &str, urls: &[String], dest: &Path) -> Vec<(String, PathBuf)> {
    if urls.is_empty() || std::fs::create_dir_all(dest).is_err() {
        return Vec::new();
    }

    let header = header(kind, repo, base);
    let mut files = Vec::new();

    for (i, url) in urls.iter().take(MAX_IMAGES).enumerate() {
        let file = dest.join(format!("image-{}.{}", i + 1, extension(url)));

        if fetch(kind, base, url, header.as_deref(), &file) {
            files.push((url.clone(), file));
        }
    }

    files
}

/// URL into FILE: with the token where it goes (`authed`), else (or when that fails) plain.
fn fetch(kind: Kind, base: &str, url: &str, header: Option<&str>, file: &Path) -> bool {
    if let (Some(authed), Some(header)) = (authed(kind, url, base), header)
        && super::run::download(&authed, Some(header), file).is_ok()
    {
        return true;
    }

    super::run::download(url, None, file).is_ok()
}

fn header(kind: Kind, repo: &Path, base: &str) -> Option<String> {
    match kind {
        Kind::Github => super::run::gh(repo, &["auth", "token"])
            .ok()
            .map(|token| format!("Authorization: token {}", token.trim())),
        Kind::Linear => super::linear::key().ok().map(|key| format!("Authorization: {key}")),
        Kind::Gitlab => gitlab_token(repo, host_of(base)?).map(|token| format!("PRIVATE-TOKEN: {token}")),
    }
}

/// `glab`'s token for HOST, else `$GITLAB_TOKEN`.
fn gitlab_token(repo: &Path, host: &str) -> Option<String> {
    let stored = super::run::glab(repo, &["config", "get", "token", "--host", host]).ok();
    let env = std::env::var("GITLAB_TOKEN").ok();

    [stored, env]
        .into_iter()
        .flatten()
        .map(|token| token.trim().to_string())
        .find(|token| !token.is_empty())
}

fn host_of(url: &str) -> Option<&str> {
    url.split("//")
        .nth(1)?
        .split('/')
        .next()
        .filter(|host| !host.is_empty())
}

/// The URL that takes the token, None: the token never goes to URL (another host).
fn authed(kind: Kind, url: &str, base: &str) -> Option<String> {
    let host = host_of(url).unwrap_or_default();

    let own = match kind {
        Kind::Github => host == "github.com" || host.ends_with(".githubusercontent.com"),
        Kind::Linear => host == "uploads.linear.app",
        Kind::Gitlab => return gitlab_api_url(url, base),
    };

    own.then(|| url.to_string())
}

/// `https://HOST/<project>/uploads/<secret>/<file>` on BASE's host → its API URL, the one that
/// takes a token (the web URL sends a token-only client to the sign-in page).
fn gitlab_api_url(url: &str, base: &str) -> Option<String> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;

    if host_of(base) != Some(host) {
        return None;
    }

    let (project, upload) = path.split_once("/uploads/")?;
    let project = project.trim_end_matches("/-");
    let id = project
        .strip_prefix("-/project/")
        .map_or_else(|| project.replace('/', "%2F"), str::to_string);

    Some(format!("https://{host}/api/v4/projects/{id}/uploads/{upload}"))
}

fn extension(url: &str) -> &'static str {
    let path = url.split(['?', '#']).next().unwrap_or_default().to_lowercase();

    ["png", "jpg", "jpeg", "gif", "webp", "svg"]
        .into_iter()
        .find(|ext| path.ends_with(&format!(".{ext}")))
        .unwrap_or("png")
}

#[cfg(test)]
pub(super) fn authed_for_tests(kind: Kind, url: &str, base: &str) -> Option<String> {
    authed(kind, url, base)
}
