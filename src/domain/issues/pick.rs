//! An issue → a task: its text, comments, images, and the line that makes the tracker link the PR.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::infra::trackers::{self, Comment, Issue, Kind};

/// An issue picked for a new thread, with all the task needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pick {
    pub repo: PathBuf,
    pub kind: Kind,
    pub issue: Issue,
    pub comments: Vec<Comment>,
    /// The task text: issue, comments, image files, PR reference.
    pub task: String,
}

/// Issue ID of REPO's tracker with its comments and images (blocking: several calls).
pub(crate) fn fetch(repo: &Path, id: &str) -> Result<Pick, String> {
    let tracker = trackers::open(repo).ok_or("0 tracker in .codehead/tracker.toml")?;
    let issue = tracker.get(id)?;
    let comments = tracker.comments(id).unwrap_or_default();
    let base = project_url(&issue.url);
    let urls: Vec<String> = std::iter::once(issue.body.as_str())
        .chain(comments.iter().map(|comment| comment.body.as_str()))
        .flat_map(|text| trackers::image_links(text, &base))
        .collect();
    let dest = super::dir()
        .join("images")
        .join(format!("{}-{}", crate::engine::new_id(), file_safe(&issue.id)));
    let images = trackers::download_images(tracker.kind(), repo, &base, &urls, &dest);
    let reference = tracker.reference(&issue);
    let task = task_text(tracker.kind(), &issue, &comments, &images, &reference);

    Ok(Pick {
        repo: repo.to_path_buf(),
        kind: tracker.kind(),
        issue,
        comments,
        task,
    })
}

/// The task of ISSUE. IMAGES: (url, file). REFERENCE: the line for the PR text (`Closes #12`).
pub(crate) fn task_text(
    kind: Kind,
    issue: &Issue,
    comments: &[Comment],
    images: &[(String, PathBuf)],
    reference: &str,
) -> String {
    let mut text = format!("{}\n\n", issue.title.trim());

    let by = if issue.author.is_empty() {
        String::new()
    } else {
        format!(" · by {}", issue.author)
    };

    let _ = writeln!(text, "Issue: {} {}{by} · {}", kind.label(), issue.id, issue.url);

    if !issue.body.trim().is_empty() {
        let _ = write!(text, "\n{}\n", issue.body.trim());
    }

    if !comments.is_empty() {
        text.push_str("\nComments:\n");

        for comment in comments {
            let _ = writeln!(
                text,
                "- {} ({}): {}",
                comment.author,
                day(&comment.created),
                comment.body.trim()
            );
        }
    }

    let _ = write!(text, "\nPR description: add `{reference}` so the tracker links the PR.");

    if images.is_empty() {
        return text;
    }

    text.push_str("\n\nImages:\n");

    for (url, file) in images {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let _ = writeln!(text, "- {url} is {name}");
    }

    // last: the chat reads each line under it as a file
    let _ = write!(text, "\n{}", crate::domain::chat::ATTACHMENTS);

    for (_, file) in images {
        let _ = write!(text, "\n- {}", file.display());
    }

    text
}

/// The date part of an ISO 8601 stamp.
fn day(created: &str) -> &str {
    created.split('T').next().unwrap_or(created)
}

/// The part of issue URL before `/-/issues/` or `/issues/`: GitLab's relative `/uploads/…` join it.
fn project_url(url: &str) -> String {
    url.split("/-/issues/")
        .next()
        .and_then(|head| head.split("/issues/").next())
        .unwrap_or_default()
        .to_string()
}

fn file_safe(id: &str) -> String {
    id.chars()
        .map(|char_at| if char_at.is_ascii_alphanumeric() { char_at } else { '-' })
        .collect()
}
