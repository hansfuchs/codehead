use super::*;

/// What a shell that writes READS says about its last command.
fn after(reads: &[&[u8]]) -> (Option<i32>, u64) {
    let exits = Exits::default();
    let mut scanner = Scanner::default();

    exits.started();

    for read in reads {
        scanner.scan(read, &exits);
    }

    (exits.last(), exits.failures())
}

#[test]
fn a_mark_tells_how_the_last_command_ended() {
    assert_eq!(after(&[b"plain text"]), (None, 0));
    assert_eq!(after(&[b"\x1b]133;D;0\x07"]), (Some(0), 0));
    assert_eq!(after(&[b"out\x1b]133;D;101\x1b\\$ "]), (Some(101), 1));
    assert_eq!(after(&[b"\x1b]133;D;130\x07"]), (Some(130), 0));
    assert_eq!(after(&[b"\x1b]133;D\x07"]), (Some(0), 0));
}

#[test]
fn a_command_that_starts_forgets_the_last_code() {
    let long = b"\x1b]133;C;cmdline_url=cargo%20test%20--locked%20--all-targets\x07";

    assert_eq!(after(&[b"\x1b]133;D;1\x07", long]), (None, 1));
}

/// bash and zsh, enter on an empty line: the prompt tells the last code again.
#[test]
fn a_prompt_without_a_command_is_no_second_failure() {
    let end = b"\x1b]133;D;1\x07";

    assert_eq!(after(&[end, end]), (Some(1), 1));
}

#[test]
fn a_mark_that_reads_cut_anywhere_counts_once() {
    let bytes = b"\x1b\x1b]133;D;7\x1b\\";

    for cut in 0..bytes.len() {
        let (head, tail) = bytes.split_at(cut);

        assert_eq!(after(&[head, tail]), (Some(7), 1), "cut at {cut}");
    }
}
