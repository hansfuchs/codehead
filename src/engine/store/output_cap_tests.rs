use super::{HEAD, OUTPUT_CAP, TAIL, cap_output, cut_lines, cut_parts, output_bytes};

#[test]
fn a_long_output_keeps_its_start_and_its_end_and_the_mark_names_the_cut_bytes() {
    let long = format!("start {} the end", "é".repeat(OUTPUT_CAP));

    let cut = cap_output(long.clone());
    let (head, bytes, tail) = cut_parts(&cut).unwrap();

    assert!(head.starts_with("start é") && head.len() <= HEAD);
    assert!(tail.ends_with("é the end") && tail.len() <= TAIL);
    assert_eq!(head.len() + bytes + tail.len(), long.len());
    assert_eq!(output_bytes(&cut), long.len());
    assert_eq!(cut_lines(&cut), Some(1));
}

#[test]
fn the_mark_names_the_lines_of_the_whole_output() {
    let long = "line of output\n".repeat(OUTPUT_CAP / 10);

    let cut = cap_output(long.clone());

    assert_eq!(cut_lines(&cut), Some(long.lines().count()));
    assert_eq!(output_bytes(&cut), long.len());
    assert_eq!(cut_lines("kept\n… +20 B\nend"), None);
}

#[test]
fn a_short_output_and_an_old_mark_count_their_own_bytes() {
    let short = cap_output("ok".into());

    assert_eq!(short, "ok");
    assert_eq!(output_bytes(&short), 2);
    assert_eq!(output_bytes("kept\n… +20 B"), "kept".len() + 20);
    assert_eq!(output_bytes("kept\n…"), "kept\n…".len());
    assert_eq!(output_bytes("kept\n… +many B"), "kept\n… +many B".len());
}
