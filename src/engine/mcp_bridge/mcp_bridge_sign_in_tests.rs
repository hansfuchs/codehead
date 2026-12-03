use super::*;

#[test]
fn the_pkce_challenge_matches_the_rfc_example() {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

    let value = challenge(verifier);

    assert_eq!(value, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
}

#[test]
fn base64url_has_0_padding() {
    let encoded = [
        base64url(b"f"),
        base64url(b"fo"),
        base64url(b"foo"),
        base64url(&[0xfb, 0xff]),
    ];

    assert_eq!(encoded, ["Zg", "Zm8", "Zm9v", "-_8"]);
}

#[test]
fn the_metadata_link_comes_from_www_authenticate() {
    let header =
        r#"Bearer error="invalid_token", resource_metadata="https://x.dev/.well-known/oauth-protected-resource/mcp""#;

    let link = metadata_link(header);

    assert_eq!(
        link.as_deref(),
        Some("https://x.dev/.well-known/oauth-protected-resource/mcp")
    );
    assert_eq!(metadata_link("Bearer realm=\"x\""), None);
}

#[test]
fn a_url_splits_into_origin_and_path() {
    let parts = [
        split_url("https://mcp.linear.app/mcp"),
        split_url("https://x.dev"),
        split_url("https://x.dev/a/b/?q=1"),
    ];

    assert_eq!(
        parts,
        [
            ("https://mcp.linear.app".to_string(), "/mcp".to_string()),
            ("https://x.dev".to_string(), String::new()),
            ("https://x.dev".to_string(), "/a/b".to_string()),
        ]
    );
}

#[test]
fn the_callback_gives_the_code_only_with_the_right_state() {
    let good = callback_result("/callback?code=c1&state=s1", "s1");
    let forged = callback_result("/callback?code=c1&state=s2", "s1");
    let refused = callback_result("/callback?error=access_denied&error_description=no", "s1");

    assert_eq!(good, Ok("c1".to_string()));
    assert!(forged.unwrap_err().contains("state"));
    assert_eq!(refused, Err("access_denied no".to_string()));
}

#[test]
fn the_authorize_url_carries_pkce_state_resource_and_scopes() {
    let endpoints = Endpoints {
        authorization: "https://auth.x.dev/authorize".into(),
        resource: "https://x.dev/mcp".into(),
        scopes: vec!["read".into(), "write".into()],
        ..Default::default()
    };

    let link = authorize_url(&endpoints, "c1", "http://127.0.0.1:5/callback", "ch", "s1");

    assert_eq!(
        link,
        "https://auth.x.dev/authorize?response_type=code&client_id=c1&redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2Fcallback&code_challenge=ch&code_challenge_method=S256&state=s1&resource=https%3A%2F%2Fx.dev%2Fmcp&scope=read%20write"
    );
}

/// Discovery against a real server: `cargo test live_discovery -- --ignored`.
#[test]
#[ignore = "needs the network"]
fn live_discovery_finds_linears_endpoints() {
    let endpoints = discover("https://mcp.linear.app/mcp");

    assert_eq!(
        endpoints,
        Endpoints {
            authorization: "https://mcp.linear.app/authorize".into(),
            token: "https://mcp.linear.app/token".into(),
            registration: "https://mcp.linear.app/register".into(),
            resource: "https://mcp.linear.app/mcp".into(),
            scopes: vec!["read".into(), "write".into()],
        }
    );
}
