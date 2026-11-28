use super::names_option;

#[test]
fn a_unique_prefix_names_a_long_option() {
    assert!(names_option("--file", "--file"));
    assert!(names_option("--file=x", "--file"));
    assert!(names_option("--fil=x", "--file"));
    assert!(names_option("--fi", "--file"));
    assert!(!names_option("--f", "--file"));
    assert!(!names_option("--files", "--file"));
    assert!(!names_option("-f", "--file"));
}
