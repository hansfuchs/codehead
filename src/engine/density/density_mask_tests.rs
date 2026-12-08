use super::*;

fn mask(text: &str, syntax: u16) -> Vec<bool> {
    let lines: Vec<&str> = text.split('\n').collect();

    masked(&lines, syntax)
}

const RUST: u16 = SLASH | RAW | CHAR | SPANS;

#[test]
fn rust_strings_chars_and_lifetimes() {
    let raw = mask("let a = r#\"\nx \" y\n\"#;\nb();", RUST);
    let quote_char = mask("let q = '\"';\nfn f<'a>(x: &'a str) {}\nc();", RUST);
    let spans = mask("let s = \"one\ntwo\";\nd();", RUST);

    assert_eq!(raw, [false, true, true, false]);
    assert_eq!(quote_char, [false, false, false]);
    assert_eq!(spans, [false, true, false]);
}

#[test]
fn comments_end_strings_never() {
    let line_comment = mask("x(); // a \" quote\ny();", RUST);
    let block = mask("/* a\n\" b\n*/ z();\nw();", RUST);

    assert_eq!(line_comment, [false, false]);
    assert_eq!(block, [false, true, true, false]);
}

#[test]
fn script_strings_and_heredocs() {
    let python = mask("s = \"\"\"\ndoc\n\"\"\"\nx = 'it\\'s'\ny = 1", HASH | TRIPLE);
    let shell = mask(
        "cat <<EOF\nif x; then\nEOF\necho 'a\\'\nb",
        HASH | SPANS | HEREDOC | BACKTICK | VERBATIM_SINGLE,
    );
    let script = mask("const a = 'x\nconst b = `\n${a}\n`;", SLASH | BACKTICK);

    assert_eq!(python, [false, true, true, false, false]);
    assert_eq!(shell, [false, true, true, false, false]);
    assert_eq!(script, [false, false, true, true]);
}
