use super::*;

#[test]
fn the_add_line_trusts_security_and_keeps_the_secret_in_hex() {
    let line = add_line("codehead", "login/claude", r#"{"token":"sk a"}"#);

    assert_eq!(
        line.as_deref(),
        Ok(concat!(
            "add-generic-password -s \"codehead\" -a \"login/claude\" -c cdhd -T /usr/bin/security",
            " -X 7b22746f6b656e223a22736b2061227d\n"
        ))
    );
}

#[test]
fn names_keep_spaces_and_quotes_as_1_word() {
    let line = add_line("code head", r#"a"b\c"#, "päss").unwrap_or_default();

    assert!(line.contains(r#"-s "code head" -a "a\"b\\c" -c"#), "{line}");
    assert!(line.ends_with("-X 70c3a47373\n"), "{line}");
}

#[test]
fn names_and_secrets_that_would_break_the_line_are_refused() {
    let refused = [
        add_line("", "x", "secret"),
        add_line("codehead", "x\ny", "secret"),
        add_line("codehead", "x", ""),
    ];

    assert!(refused.iter().all(Result::is_err));
}

#[test]
fn the_password_line_is_plain_in_quotes_or_hex_first() {
    let plain = password("keychain: \"x\"\npassword: \"{\"token\":\"sk\"}\"\n");
    let hex_like = password("password: \"0xdead\"\n");
    let umlaut = password("password: 0x70C3A47373  \"p\\303\\244ss\"\n");
    let lines = password("password: 0x74776F0A6C696E6573  \"two\\012lines\"\n");
    let none = password("security: SecKeychainSearchCopyNext: The specified item could not be found\n");

    assert_eq!(plain.as_deref(), Some(r#"{"token":"sk"}"#));
    assert_eq!(hex_like.as_deref(), Some("0xdead"));
    assert_eq!(umlaut.as_deref(), Some("päss"));
    assert_eq!(lines.as_deref(), Some("two\nlines"));
    assert_eq!(none, None);
}

/// The real `security` on a keychain file of its own (never the owner's): `cargo test
/// keychain -- --ignored`. A sandbox that hides the keychain service fails it.
#[test]
#[ignore = "needs the macOS keychain service"]
fn an_added_item_reads_back_with_the_creator_code() {
    let dir = std::env::temp_dir().join(format!("codehead-keychain-{}", std::process::id()));
    let file = dir.join("test.keychain-db");
    let path = file.to_string_lossy().to_string();
    let run = |args: &[&str]| Command::new(SECURITY).args(args).output().expect("security");

    std::fs::create_dir_all(&dir).expect("temp dir");
    run(&["create-keychain", "-p", "x", &path]);

    let line = add_line("codehead", "a b", "päss \"x\"").expect("line");
    let mut child = Command::new(SECURITY)
        .arg("-i")
        .stdin(Stdio::piped())
        .spawn()
        .expect("security -i");

    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(line.replace('\n', &format!(" {path}\n")).as_bytes())
        .expect("write");
    child.wait().expect("wait");

    let found = run(&["find-generic-password", "-s", "codehead", "-a", "a b", "-g", &path]);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        password(&String::from_utf8_lossy(&found.stderr)).as_deref(),
        Some("päss \"x\"")
    );
    assert!(String::from_utf8_lossy(&found.stdout).contains(&creator_attribute()));
}
