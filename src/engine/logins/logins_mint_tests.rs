use super::*;

const MARKS: (&str, &str) = ("Your OAuth token (valid for", "Store this token");

#[test]
fn token_between_the_marks_of_the_last_screen() {
    let output = "\u{1b}[2J\u{1b}[1;1HYour OAuth token (valid for 1 year):\r\n\u{1b}[33mold-token-0000000000000\u{1b}[39m\r\n\
                  Store this token securely.\r\n\u{1b}[2J\u{1b}]0;title\u{7}✔ Long-lived authentication token created\r\n\
                  Your OAuth token (valid for 1 year):\r\n\u{1b}[33msk-ant-oat01-abcdefghij_KLMNOP-1234\u{1b}[39m\r\n\
                  Store this token securely. You won't be able to see it again.\r\n";

    let token = token_in(output, MARKS);

    assert_eq!(token.as_deref(), Some("sk-ant-oat01-abcdefghij_KLMNOP-1234"));
}

#[test]
fn wrapped_token_lines_join() {
    let output = "Your OAuth token (valid for 1 year):\n  sk-ant-oat01-abcdefghij\n  KLMNOPQRST-12\n\nStore this token";

    let token = token_in(output, MARKS);

    assert_eq!(token.as_deref(), Some("sk-ant-oat01-abcdefghijKLMNOPQRST-12"));
}

#[test]
fn no_token_without_the_marks_or_with_junk() {
    let cancelled = token_in("Paste code here if prompted >\n^C", MARKS);
    let junk = token_in(
        "Your OAuth token (valid for 1 year):\nnot a token at all!\nStore this token",
        MARKS,
    );

    assert_eq!(cancelled, None);
    assert_eq!(junk, None);
}

#[test]
fn script_arguments_per_os() {
    let file = Path::new("/tmp/x/typescript");

    let macos = script_args("macos", file, &["claude", "setup-token"]);
    let linux = script_args("linux", file, &["claude", "setup-token"]);

    assert_eq!(macos, ["-q", "/tmp/x/typescript", "claude", "setup-token"]);
    assert_eq!(linux, ["-q", "-e", "-c", "claude setup-token", "/tmp/x/typescript"]);
}

#[test]
fn escapes_and_carriage_returns_go() {
    let plain = strip_escapes("\u{1b}[1;32mok\u{1b}[0m\r\n\u{1b}]8;;https://x\u{1b}\\link\u{1b}]8;;\u{1b}\\");

    assert_eq!(plain, "ok\nlink");
}
