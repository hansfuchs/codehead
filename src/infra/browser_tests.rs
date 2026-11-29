use super::openable;

#[test]
fn only_web_and_mail_links_open() {
    assert!(openable("https://github.com/o/r/pull/1"));
    assert!(openable("HTTP://example.com"));
    assert!(openable("mailto:a@b.c"));
    assert!(!openable("smb://host/share"));
    assert!(!openable("vscode://file/x"));
    assert!(!openable("payload.desktop"));
    assert!(!openable("-a Terminal"));
    assert!(!openable("javascript:alert(1)"));
}
