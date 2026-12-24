use super::*;

#[test]
fn the_last_header_block_names_the_status() {
    let text = "HTTP/1.1 100 Continue\r\n\r\nHTTP/2 401 \r\nWWW-Authenticate: Bearer x\r\nMcp-Session-Id: abc\r\n\r\n{\"a\":1}";

    let reply = parse(text);

    assert_eq!(reply.status, 401);
    assert_eq!(reply.header("mcp-session-id"), Some("abc"));
    assert_eq!(reply.body, "{\"a\":1}");
    assert!(!reply.ok());
}

#[test]
fn a_reply_without_a_body_parses() {
    let reply = parse("HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n");

    assert_eq!(reply.status, 202);
    assert!(reply.ok());
    assert_eq!(reply.body, "");
}

#[test]
fn form_values_are_percent_encoded() {
    let encoded = encode("a b/c?d=é");

    assert_eq!(encoded, "a%20b%2Fc%3Fd%3D%C3%A9");
}

#[test]
fn a_query_param_is_decoded() {
    let target = "/callback?code=x%2By+z&state=s1";

    let code = query_param(target, "code");

    assert_eq!(code.as_deref(), Some("x+y z"));
    assert_eq!(query_param(target, "state").as_deref(), Some("s1"));
    assert_eq!(query_param(target, "error"), None);
}

#[test]
fn the_curl_config_keeps_the_token_out_of_argv_and_escapes_quotes() {
    let text = config(
        "POST",
        "https://x.dev/mcp",
        &["Authorization: Bearer t\"1".into()],
        Some("{\"a\":\"b\\\\n\"}"),
        9,
    );

    assert!(text.contains("header = \"Authorization: Bearer t\\\"1\""));
    assert!(text.contains("data-raw = \"{\\\"a\\\":\\\"b\\\\\\\\n\\\"}\""));
    assert!(text.contains("max-time = 9"));
}

/// A line break in an agent's session id would add curl options: any URL fetched, any file written.
#[test]
fn a_header_with_a_line_break_is_refused() {
    let header = "Mcp-Session-Id: x\"\nurl = \"file:///etc/hostname".to_string();

    let sent = request("POST", "http://127.0.0.1:1/", &[header], None, 1);

    assert!(sent.unwrap_err().starts_with("control character"));
}

/// Curl reads a config line by line, and takes a value of `data-binary` that starts with `@` for a file name.
#[test]
fn a_body_stays_one_config_line() {
    let text = config("POST", "https://x.dev/", &[], Some("@a\r\nurl = \"b\""), 1);

    assert_eq!(text.lines().last(), Some("data-raw = \"@a\\r\\nurl = \\\"b\\\"\""));
}
