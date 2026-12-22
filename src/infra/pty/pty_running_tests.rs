use super::*;

fn named(line: &str) -> String {
    tidy(&line.split(' ').map(str::to_string).collect::<Vec<_>>())
}

#[test]
fn a_command_reads_as_the_owner_typed_it() {
    assert_eq!(named("cargo watch -x check"), "cargo watch -x check");
    assert_eq!(named("/usr/bin/htop"), "htop");
    assert_eq!(named("node /usr/bin/pnpm dev"), "pnpm dev");
    assert_eq!(named("node server.js"), "node server.js");
    assert_eq!(named("-zsh"), "zsh");
}

#[test]
fn control_characters_never_reach_the_screen() {
    assert_eq!(tidy(&["echo".into(), "a\x1b[2Jb".into()]), "echo a [2Jb");
    assert_eq!(tidy(&[]), "");
}
