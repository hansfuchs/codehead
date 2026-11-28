use super::{OUTPUT_CAP, cap_output, output_bytes};

#[test]
fn a_long_output_is_cut_at_a_char_boundary_and_its_mark_names_the_cut_bytes() {
    let long = "é".repeat(OUTPUT_CAP);

    let cut = cap_output(long.clone());

    assert!(cut.starts_with(&"é".repeat(OUTPUT_CAP / 2)));
    assert!(cut.ends_with(&format!("\n… +{} B", long.len() - OUTPUT_CAP)));
    assert_eq!(output_bytes(&cut), long.len());
}

#[test]
fn a_short_output_and_an_old_mark_count_their_own_bytes() {
    let short = cap_output("ok".into());

    assert_eq!(short, "ok");
    assert_eq!(output_bytes(&short), 2);
    assert_eq!(output_bytes("kept\n…"), "kept\n…".len());
    assert_eq!(output_bytes("kept\n… +many B"), "kept\n… +many B".len());
}
