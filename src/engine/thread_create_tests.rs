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
