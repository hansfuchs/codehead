use std::path::{Path, PathBuf};

use super::{Link, attach, label, mark_seen, of_chain, of_issue, with_thread};
use crate::infra::trackers::{BranchPr, Comment, Issue, Kind, Phase};

/// A link in a repo path of its own (the data dir is shared by the tests of 1 process).
fn link(issue: &str, chain: &str) -> Link {
    Link {
        repo: std::env::temp_dir().join(format!("issues-{}", crate::engine::new_id())),
        kind: Kind::Github,
        issue: issue.into(),
        title: "Bug".into(),
        url: String::new(),
        chain: chain.into(),
        phase: None,
        prs: Vec::new(),
        seen: Vec::new(),
    }
}

fn comment(id: &str, author: &str, body: &str) -> Comment {
    Comment {
        id: id.into(),
        author: author.into(),
        body: body.into(),
        created: "2026-11-02T09:00:00Z".into(),
    }
}

#[test]
fn an_issue_attaches_to_1_chain_the_newest_start_wins() {
    let first = link("12", &crate::engine::new_id());
    let mut second = first.clone();

    second.chain = crate::engine::new_id();
    attach(first.clone());
    attach(second.clone());

    assert_eq!(
        of_issue(&first.repo, "12").map(|found| found.chain),
        Some(second.chain.clone())
    );
    assert_eq!(of_chain(&first.chain), None);
    assert_eq!(of_chain(&second.chain).map(|found| found.issue), Some("12".to_string()));
    assert_eq!(
        of_issue(Path::new("/elsewhere"), "12").filter(|found| found.repo == first.repo),
        None
    );
}

#[test]
fn with_thread_lists_the_issues_whose_chain_exists() {
    let kept = link("1", &crate::engine::new_id());
    let mut gone = kept.clone();

    gone.issue = "2".into();
    gone.chain = crate::engine::new_id();
    attach(kept.clone());
    attach(gone);

    let ids = with_thread(&kept.repo, std::slice::from_ref(&kept.chain));

    assert_eq!(ids, ["1"]);
}

#[test]
fn mark_seen_adds_each_comment_id_once() {
    let saved = link("5", &crate::engine::new_id());

    attach(saved.clone());
    mark_seen(&saved.chain, &["a".into(), "b".into()]);
    mark_seen(&saved.chain, &["b".into(), "c".into()]);

    assert_eq!(of_chain(&saved.chain).unwrap().seen, ["a", "b", "c"]);
}

#[test]
fn labels_per_kind() {
    let mut linear = link("ENG-3", "x");

    linear.kind = Kind::Linear;

    assert_eq!(label(&link("12", "x")), "GitHub #12");
    assert_eq!(label(&linear), "Linear ENG-3");
}

#[test]
fn task_text_holds_issue_comments_images_and_the_reference() {
    let issue = Issue {
        id: "12".into(),
        title: " Crash on start ".into(),
        body: "Steps: run it.".into(),
        url: "https://github.com/o/r/issues/12".into(),
        author: "ana".into(),
        ..Issue::default()
    };
    let images = [("https://x.io/1.png".to_string(), PathBuf::from("/data/image-1.png"))];

    let text = super::pick::task_text(
        Kind::Github,
        &issue,
        &[comment("c1", "bo", "same")],
        &images,
        "Closes #12",
    );

    assert!(text.starts_with("Crash on start\n\nIssue: GitHub 12 · by ana · https://github.com/o/r/issues/12\n"));
    assert!(text.contains("\nSteps: run it.\n"));
    assert!(text.contains("- bo (2026-11-02): same\n"));
    assert!(text.contains("- https://x.io/1.png is image-1.png\n"));

    let (body, files) = crate::domain::chat::attachments(&text);

    assert!(body.contains("add `Closes #12` so the tracker links the PR."));
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "/data/image-1.png");
}

/// The comment codehead writes to link its PR is not news for the owner.
#[test]
fn codeheads_own_link_comment_is_not_new() {
    let url = "https://github.com/o/r/pull/7";
    let mut saved = link("5", "own-link");

    saved.prs = vec![url.into()];
    saved.seen = vec!["c1".into()];

    let comments = vec![
        comment("c1", "bo", "old"),
        comment("c2", "me", &format!("PR: {url}")),
        comment("c3", "me", &format!("MR: {url}\n")),
        comment("c4", "bo", &format!("PR: {url} looks good")),
    ];
    let new: Vec<String> = super::sync::unseen(comments, &saved)
        .into_iter()
        .map(|comment| comment.id)
        .collect();

    assert_eq!(new, ["c4"]);
}

#[test]
fn phase_of_prs_merged_wins_over_open() {
    let pr = |merged, open| BranchPr {
        url: "u".into(),
        merged,
        open,
    };

    assert_eq!(super::sync::phase_of(&[]), None);
    assert_eq!(super::sync::phase_of(&[pr(false, false)]), None);
    assert_eq!(super::sync::phase_of(&[pr(false, true)]), Some(Phase::Review));
    assert_eq!(
        super::sync::phase_of(&[pr(false, true), pr(true, false)]),
        Some(Phase::Done)
    );
}

#[test]
fn comments_prompt_lists_author_and_text() {
    let prompt = super::comments_prompt("GitHub #12", &[comment("1", "ana", " ok \n"), comment("2", "bo", "no")]);

    assert_eq!(prompt, "New comments on GitHub #12:\n- ana: ok\n- bo: no");
}

#[test]
fn a_failed_branch_link_shows_as_a_tracker_error_in_the_thread() {
    let repo = std::env::temp_dir().join(format!("issues-link-{}", crate::engine::new_id()));
    let config = crate::infra::trackers::config_path(&repo);

    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "[tracker]\nkind = \"github\"\nstatus = false\n").unwrap();

    let mut thread = crate::engine::store::Thread::new("t", "task", &repo, Vec::new());
    let pick = super::Pick {
        repo: repo.clone(),
        kind: Kind::Github,
        issue: Issue {
            id: "12".into(),
            ..Issue::default()
        },
        comments: Vec::new(),
        task: String::new(),
    };

    thread.id = crate::engine::new_id();
    thread.branch = Some("12-crash".into());
    thread.base_commit = Some("abc".into());
    thread.save().unwrap();
    super::start(&pick, &thread);

    let errors = (0..150).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));

        let errors: Vec<String> = crate::engine::store::events(&thread.id)
            .into_iter()
            .filter_map(|event| match event.kind {
                crate::engine::store::Kind::Error { message } => Some(format!("{}: {message}", event.agent?)),
                _ => None,
            })
            .collect();

        (!errors.is_empty()).then_some(errors)
    });

    assert_eq!(
        errors,
        Some(vec![
            "tracker: GitHub #12: branch 12-crash not linked: gh: 0 calls in tests".to_string()
        ])
    );
}
