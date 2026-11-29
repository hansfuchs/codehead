//! Status back and comments in, by a local poll: a thread start moves its issue to started; when
//! the thread view opens, codehead reads the branch's PRs (open → review + PR links, merged →
//! done) and the issue's new comments. 0 webhook, 0 trigger, 0 auto-prompt.

use super::{Link, Pick};
use crate::engine::store::Thread;
use crate::infra::trackers::{self, BranchPr, Comment, Config, Phase, Tracker};

/// What 1 poll of a thread's issue found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Poll {
    pub chain: String,
    /// `GitHub #12`.
    pub label: String,
    /// Comments the owner has not seen, oldest first.
    pub comments: Vec<Comment>,
    /// The phase the tracker got in this poll.
    pub moved: Option<Phase>,
    /// Why a tracker call failed (the row shows it muted).
    pub error: Option<String>,
}

/// PICK starts THREAD: the link to its chain saved (the task's comments: seen), then, in the
/// background, the thread's branch linked (GitHub) and the issue to started (status back on).
pub(crate) fn start(pick: &Pick, thread: &Thread) {
    let chain = crate::domain::lineage::chain_of(thread);

    let link = Link {
        repo: pick.repo.clone(),
        kind: pick.kind,
        issue: pick.issue.id.clone(),
        title: pick.issue.title.clone(),
        url: pick.issue.url.clone(),
        chain: chain.clone(),
        phase: None,
        prs: Vec::new(),
        seen: pick.comments.iter().map(|comment| comment.id.clone()).collect(),
    };
    let label = super::label(&link);

    super::attach(link);

    let Some(config) = Config::load(&pick.repo) else {
        return;
    };

    let repo = pick.repo.clone();
    let id = pick.issue.id.clone();
    let branch = thread.branch.clone().zip(thread.base_commit.clone());
    let thread_id = thread.id.clone();

    std::thread::spawn(move || {
        let status = config.status;
        let tracker = trackers::of_config(&repo, config);

        // an unpushed base commit, a taken name: the thread goes on, the PR's `Closes #n` links
        if let Some((name, oid)) = &branch
            && let Err(error) = tracker.link_branch(&id, name, oid)
        {
            report(&thread_id, &format!("{label}: branch {name} not linked: {error}"));
        }

        if status && tracker.set_status(&id, Phase::Started).is_ok() {
            super::change(&chain, |link| link.phase = Some(Phase::Started));
        }
    });
}

/// MESSAGE as an error of the `tracker` in thread ID: a chat row and a notification.
fn report(id: &str, message: &str) {
    let event = crate::engine::store::Event::new(
        Some(TRACKER),
        crate::engine::store::Kind::Error {
            message: message.to_string(),
        },
    );

    let _ = crate::engine::store::append(id, &event);
}

/// The name tracker errors show under in the chat and the notifications.
const TRACKER: &str = "tracker";

/// The issue of THREAD's chain: status back (if on) from the branch's PRs, then its new comments.
/// Blocking (tracker + forge calls): run it off the UI thread. None: 0 issue on the chain.
pub(crate) fn poll(thread: &Thread) -> Option<Poll> {
    let chain = crate::domain::lineage::chain_of(thread);
    let link = super::of_chain(&chain)?;
    let config = Config::load(&link.repo)?;
    let status = config.status;
    let tracker = trackers::of_config(&link.repo, config);
    let mut poll = Poll {
        chain: chain.clone(),
        label: super::label(&link),
        ..Poll::default()
    };

    if status && let Some(branch) = &thread.branch {
        match trackers::branch_prs(&thread.work_dir(), branch) {
            Ok(prs) => poll.moved = status_back(tracker.as_ref(), &link, &prs, &mut poll.error),
            Err(error) => poll.error = Some(error),
        }
    }

    match tracker.comments(&link.issue) {
        Ok(comments) => poll.comments = unseen(comments, &link.seen),
        Err(error) => poll.error = poll.error.or(Some(error)),
    }

    Some(poll)
}

fn unseen(comments: Vec<Comment>, seen: &[String]) -> Vec<Comment> {
    comments
        .into_iter()
        .filter(|comment| !seen.contains(&comment.id))
        .collect()
}

/// The phase PRS call for, past LINK's: set in the tracker, new PR links sent, the link saved.
fn status_back(tracker: &dyn Tracker, link: &Link, prs: &[BranchPr], error: &mut Option<String>) -> Option<Phase> {
    let fresh: Vec<&BranchPr> = prs.iter().filter(|pr| !link.prs.contains(&pr.url)).collect();
    let mut linked = Vec::new();

    for pr in fresh {
        match tracker.link_pr(&link.issue, &pr.url) {
            Ok(()) => linked.push(pr.url.clone()),
            Err(why) => *error = Some(why),
        }
    }

    let target = phase_of(prs).filter(|phase| link.phase.is_none_or(|had| had < *phase));
    let moved = target.filter(|phase| match tracker.set_status(&link.issue, *phase) {
        Ok(()) => true,
        Err(why) => {
            *error = Some(why);
            false
        }
    });

    if !linked.is_empty() || moved.is_some() {
        super::change(&link.chain, |saved| {
            saved.prs.extend(linked);
            saved.phase = moved.or(saved.phase);
        });
    }

    moved
}

/// The phase PRS show: a merged one → done, an open one → review, else None.
pub(crate) fn phase_of(prs: &[BranchPr]) -> Option<Phase> {
    if prs.iter().any(|pr| pr.merged) {
        return Some(Phase::Done);
    }

    prs.iter().any(|pr| pr.open).then_some(Phase::Review)
}

/// The text the lead gets for COMMENTS of the issue LABEL.
pub(crate) fn comments_prompt(label: &str, comments: &[Comment]) -> String {
    let lines: Vec<String> = comments
        .iter()
        .map(|comment| format!("- {}: {}", comment.author, comment.body.trim()))
        .collect();

    format!("New comments on {label}:\n{}", lines.join("\n"))
}
