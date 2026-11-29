use super::*;

#[test]
fn double_star_crosses_dirs_single_star_does_not() {
    let deep = matches("src/parser/**", "src/parser/a/b.rs");
    let flat = matches("src/*.rs", "src/parser/b.rs");

    assert!(deep);
    assert!(!flat);
    assert!(matches("src/*.rs", "src/main.rs"));
}

#[test]
fn a_pattern_without_slash_matches_the_name_in_any_dir() {
    let go = matches("*.go", "cmd/app/main.go");

    assert!(go);
    assert!(!matches("*.go", "cmd/app/main.rs"));
}

#[test]
fn leading_double_star_matches_the_root_too() {
    assert!(matches("**/bench/*.ts", "bench/x.ts"));
    assert!(matches("**/bench/*.ts", "pkg/bench/x.ts"));
    assert!(!matches("**/bench/*.ts", "pkg/benchx/x.ts"));
}

#[test]
fn exact_paths_and_question_marks() {
    assert!(matches("Cargo.lock", "Cargo.lock"));
    assert!(matches("./src/a?.rs", "src/ab.rs"));
    assert!(!matches("src/a?.rs", "src/a/.rs"));
    assert!(!matches("", "src/a.rs"));
}
