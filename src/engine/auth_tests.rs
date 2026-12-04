use serde_json::json;

use super::{Role, agent_token, authorize, owner_key, role};

#[test]
fn the_owner_key_and_an_agent_token_give_their_roles() {
    let key = owner_key().unwrap();
    let token = agent_token("auth-thread-a", "ada").unwrap();

    let owner = role("auth-thread-a", Some(&key));
    let agent = role("auth-thread-a", Some(&token));
    let again = agent_token("auth-thread-a", "ada").unwrap();

    assert_eq!(owner, Role::Owner);
    assert_eq!(agent, Role::Agent("ada".into()));
    assert_eq!(again, token, "1 token per agent and thread");
}

#[test]
fn a_token_of_another_thread_or_none_is_anyone() {
    let token = agent_token("auth-thread-b", "ada").unwrap();

    let other = role("auth-thread-c", Some(&token));
    let none = role("auth-thread-b", None);
    let wrong = role("auth-thread-b", Some("00"));

    assert_eq!(other, Role::Anyone);
    assert_eq!(none, Role::Anyone);
    assert_eq!(wrong, Role::Anyone);
}

#[test]
fn an_agent_sends_only_agent_ops_under_its_own_name() {
    let agent = Role::Agent("ada".into());

    let send = authorize(
        &agent,
        json!({"op": "send", "from": "owner", "to": "bob", "token": "x"}),
    )
    .unwrap();
    let tool = authorize(&agent, json!({"op": "tool", "agent": "bob", "name": "projects"})).unwrap();
    let answer = authorize(&agent, json!({"op": "answer", "id": "gate-1", "allow": true}));
    let prompt = authorize(&agent, json!({"op": "prompt", "text": "x"}));
    let subscribe = authorize(&agent, json!({"op": "subscribe"}));

    // an agent never lets itself out of the sandbox (`>sandbox`: the owner's)
    let sandbox = authorize(&agent, json!({"op": "sandbox", "agent": "ada", "out": true}));

    assert_eq!(send["from"], "ada");
    assert!(send.get("token").is_none(), "the token never reaches the host's log");
    assert_eq!(tool["agent"], "ada");
    assert!(answer.is_err());
    assert!(prompt.is_err());
    assert!(subscribe.is_err());
    assert!(sandbox.is_err());
}

#[test]
fn anyone_pings_only_the_owner_sends_all() {
    let ping = authorize(&Role::Anyone, json!({"op": "ping"}));
    let stop = authorize(&Role::Anyone, json!({"op": "stop"}));
    let owner = authorize(&Role::Owner, json!({"op": "answer", "id": "x", "token": "k"})).unwrap();

    assert!(ping.is_ok());
    assert!(stop.is_err());
    assert_eq!(owner["op"], "answer");
    assert!(owner.get("token").is_none());
}

#[test]
fn the_keys_dir_is_the_owners_only() {
    use std::os::unix::fs::PermissionsExt;

    // other tests move the data dir (its env) under this lock: the key and its read in 1 dir
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    owner_key().unwrap();

    let dir = std::fs::metadata(super::keys_dir()).unwrap().permissions().mode() & 0o777;
    let key = std::fs::metadata(super::keys_dir().join("owner"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;

    assert_eq!(dir, 0o700);
    assert_eq!(key, 0o600);
}
