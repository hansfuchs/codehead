use super::{decode, drop_account, identity};

/// BYTES in base64url, 0 padding: the payload of a test JWT.
fn encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();

    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |all, (i, byte)| all | (u32::from(*byte) << (16 - 8 * i)));

        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((bits >> (18 - 6 * i)) & 63) as usize]));
        }
    }

    out
}

#[test]
fn decode_reads_base64url_with_and_without_padding() {
    assert_eq!(decode("aGk").unwrap(), b"hi");
    assert_eq!(decode("aGk=").unwrap(), b"hi");
    assert_eq!(decode(&encode(b"{\"a\":1}")).unwrap(), b"{\"a\":1}");
    assert_eq!(decode("a b"), None);
}

#[test]
fn a_codex_account_has_the_login_of_its_id_token() {
    let name = format!("tst-identity-{}", crate::engine::new_id());
    let dir = super::super::dir("codex", &name);
    let claims = r#"{"email":"ops@acme.com","https://api.openai.com/auth":{"chatgpt_plan_type":"plus","chatgpt_user_id":"user-1"}}"#;
    let token = format!("e30.{}.sig", encode(claims.as_bytes()));

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("auth.json"),
        format!("{{\"tokens\":{{\"id_token\":\"{token}\"}}}}"),
    )
    .unwrap();

    let found = identity(&format!("codex@{name}"), "work").unwrap();

    assert_eq!(
        (found.email.as_str(), found.plan.as_str(), found.id.as_str()),
        ("ops@acme.com", "Plus", "user-1")
    );

    drop_account("codex", &name);

    assert!(!dir.exists());
    assert_eq!(identity(&format!("codex@{name}"), "work"), None);
}

#[test]
fn a_claude_account_has_the_login_of_its_space_dir() {
    let space = format!("tst-identity-{}", crate::engine::new_id());
    let dir = crate::engine::data_dir().join("spaces").join(&space).join("claude");
    let text =
        r#"{"oauthAccount":{"emailAddress":"me@acme.com","accountUuid":"uuid-1","organizationType":"claude_team"}}"#;

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".claude.json"), text).unwrap();

    let found = identity("claude@work", &space).unwrap();

    assert_eq!(
        (found.email.as_str(), found.plan.as_str(), found.id.as_str()),
        ("me@acme.com", "Team", "uuid-1")
    );
}
