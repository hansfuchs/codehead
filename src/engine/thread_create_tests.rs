use serde_json::json;

use super::*;

fn parent() -> Thread {
    Thread {
        id: "ab12".into(),
        title: "tokens: cut overhead".into(),
        repo: Some("/home/ada/codehead".into()),
        ..Thread::default()
    }
}

fn known() -> Vec<String> {
    vec!["ada".into(), "bob".into()]
}

#[test]
fn draft_is_kept_carries_the_parent_and_names_the_author() {
    let args = json!({"title": "bench: fix size", "message": "- cut deps", "agents": ["bob"], "where": "current"});

    let draft = draft(&parent(), "ada", &args, &known()).unwrap();

    assert_eq!(draft.title, "bench: fix size");
    assert_eq!(draft.prompt, "- cut deps");
    assert_eq!(draft.picks, ["bob"]);
    assert_eq!(draft.place, "codehead");
    assert_eq!(draft.place_choice, "Current");
    assert_eq!(draft.author, "ada");
    assert!(draft.kept);
    assert_eq!(
        draft.carry,
        [(
            Some("ab12".to_string()),
            String::new(),
            "tokens: cut overhead".to_string()
        )]
    );
}

#[test]
fn draft_defaults_to_a_new_worktree_and_the_owner_picks() {
    let draft = draft(&parent(), "ada", &json!({"message": "go"}), &known()).unwrap();

    assert_eq!(draft.place_choice, "NewWorktree");
    assert_eq!(draft.picks, [] as [String; 0]);
}

#[test]
fn draft_refuses_0_message_unknown_agents_and_unknown_wheres() {
    let refused = |args: Value| draft(&parent(), "ada", &args, &known()).unwrap_err();

    assert!(refused(json!({"title": "x"})).contains("`message` required"));
    assert!(refused(json!({"message": "x", "agents": ["eve"]})).contains("unknown agent `eve`"));
    assert!(refused(json!({"message": "x", "where": "moon"})).contains("unknown where `moon`"));
}

/// A child thread never gets more than its parent: the draft keeps the parent's access through
/// its file (Codex 0.168 lost a child thread's sandbox rules).
#[test]
fn draft_keeps_the_parents_sandbox_access_through_its_file() {
    use crate::domain::sandbox_access::{Access, Level, Rule, Template};

    let access = Access {
        template: Some(Template::Private),
        rules: vec![Rule {
            path: "/home/ada/notes".into(),
            level: Level::Read,
        }],
    };
    let thread = Thread {
        access: access.clone(),
        ..parent()
    };
    let dir = crate::infra::fixture::temp_dir("thread-create-access");
    let made = draft(&thread, "ada", &json!({"message": "go"}), &known()).unwrap();

    drafts::save(&dir, &made).unwrap();
    let loaded = drafts::load(&dir, "");

    assert_eq!(made.access, access);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].access, access);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_a_space_refuses_a_repo_in_0_space_while_spaces_exist() {
    let spaces = [crate::domain::spaces::Space {
        id: "work".into(),
        roots: vec!["/home/ada/work".into()],
        ..Default::default()
    }];
    let mut in_work = parent();

    in_work.repo = Some("/home/ada/work/api".into());

    let refused = in_a_space(&parent(), &spaces);

    assert_eq!(
        refused,
        Err("thread_create refused: codehead is in 0 space: owner adds it in settings › spaces".into())
    );
    assert_eq!(in_a_space(&in_work, &spaces), Ok(()));
    assert_eq!(in_a_space(&parent(), &[]), Ok(()), "0 spaces: as before");
}
