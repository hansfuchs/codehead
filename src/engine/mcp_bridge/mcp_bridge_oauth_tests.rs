use serde_json::json;

use super::*;

#[test]
fn a_refresh_answer_without_a_refresh_token_keeps_the_old_one() {
    let grant = Grant {
        refresh_token: "r1".into(),
        ..Default::default()
    };

    let renewed = grant
        .with_tokens(&json!({"access_token": "a2", "expires_in": 3600}), 1_000)
        .unwrap();

    assert_eq!(renewed.access_token, "a2");
    assert_eq!(renewed.refresh_token, "r1");
    assert_eq!(renewed.expires_at, 3_601_000);
}

#[test]
fn a_rotated_refresh_token_replaces_the_old_one() {
    let grant = Grant {
        refresh_token: "r1".into(),
        ..Default::default()
    };

    let renewed = grant
        .with_tokens(&json!({"access_token": "a2", "refresh_token": "r2"}), 0)
        .unwrap();

    assert_eq!(renewed.refresh_token, "r2");
    assert_eq!(renewed.expires_at, 0);
}

#[test]
fn an_answer_without_an_access_token_names_the_error() {
    let error = Grant::default()
        .with_tokens(&json!({"error": "invalid_grant", "error_description": "expired"}), 0)
        .unwrap_err();

    assert!(error.contains("expired"), "{error}");
}

#[test]
fn a_token_counts_as_expired_a_minute_before_its_end() {
    let grant = Grant {
        access_token: "a".into(),
        expires_at: 100_000,
        ..Default::default()
    };

    let early = grant.fresh(30_000);

    assert!(early);
    assert!(!grant.fresh(50_000));
    assert!(Grant { expires_at: 0, ..grant }.fresh(u64::MAX / 2));
}

fn server(name: &str, url: &str) -> Server {
    Server {
        name: name.into(),
        kind: "http".into(),
        url: Some(url.into()),
        oauth: true,
        ..Default::default()
    }
}

#[test]
fn a_grant_stays_with_the_url_it_was_given_for() {
    let grant = Grant {
        server_url: "https://a/mcp".into(),
        ..Default::default()
    };

    remember("grant-url", &grant);

    assert!(cached(&server("grant-url", "https://a/mcp")).is_some());
    assert!(cached(&server("grant-url", "https://evil/mcp")).is_none());
    assert!(
        Grant::default().belongs_to(&server("grant-url", "https://b/mcp")),
        "an old grant"
    );
}

#[test]
fn a_grant_another_process_changed_is_read_again() {
    let server = server("grant-stamp", "https://a/mcp");

    remember("grant-stamp", &Grant::default());
    let before = cached(&server);

    std::fs::create_dir_all(crate::engine::data_dir()).unwrap();
    std::fs::write(stamp_path("grant-stamp"), "another process").unwrap();

    assert!(before.is_some());
    assert!(cached(&server).is_none());
}
