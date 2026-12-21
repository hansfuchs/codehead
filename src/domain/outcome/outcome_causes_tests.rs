use super::{Place, causes, test_counts};

const CLIPPY: &str = "\
error: this block is too nested
   --> src/a.rs:12:9
    |
12  | /         if one {
13  | |         }
    | |_________^
    |
    = help: try refactoring your code to minimize nesting
    = help: for further information visit https://rust-lang.github.io

error: this block is too nested
   --> src/b.rs:40:9
    |
40  |         if two {

error[E0308]: mismatched types
  --> src/c.rs:3:5
   |
3  |     1
   |     ^ expected `()`

error: could not compile `codehead` (bin \"codehead\") due to 3 previous errors
";

#[test]
fn equal_errors_are_one_cause_with_every_place() {
    let found = causes(CLIPPY);

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].title, "this block is too nested");
    assert_eq!(found[0].help, "try refactoring your code to minimize nesting");
    assert_eq!(
        found[0].places[0],
        Place {
            file: "src/a.rs".into(),
            line: 12,
            code: "if one {".into(),
        }
    );
    assert_eq!(found[0].places[1].line, 40);
    assert_eq!(found[1].title, "mismatched types");
}

#[test]
fn a_failed_test_says_what_it_expected() {
    let found = causes(
        "thread 'chat::tests::rows_are_merged' (77) panicked at src/chat.rs:31:5:\nassertion `left == right` failed\n  left: 2\n right: 3\n",
    );

    assert_eq!(found[0].title, "rows are merged");
    assert_eq!(found[0].places[0].code, "expected 3, got 2");
    assert_eq!(found[0].places[0].line, 31);
}

#[test]
fn the_web_tools_and_pytest() {
    let types = causes(
        "src/a.ts(12,5): error TS2322: Type 'a' is not 'b'.\nsrc/b.ts:4:1 - error TS2322: Type 'a' is not 'b'.\n",
    );

    assert_eq!(types.len(), 1);
    assert_eq!(types[0].places.len(), 2);

    let lint = causes("/home/a/src/a.js\n  12:5  error  'x' is not defined  no-undef\n\n✖ 1 problem\n");

    assert_eq!(lint[0].title, "'x' is not defined");
    assert_eq!(lint[0].places[0].file, "/home/a/src/a.js");

    let python = causes("tests/a.py:12: AssertionError\nFAILED tests/a.py::test_two_rows - assert 1 == 2\n");

    assert_eq!(python[0].title, "two rows");
    assert_eq!(python[0].places[0].line, 12);
}

#[test]
fn counts_are_summed_over_the_crates() {
    let output =
        "test result: ok. 10 passed; 0 failed; 0 ignored\ntest result: FAILED. 4 passed; 1 failed; 0 ignored\n";

    assert_eq!(test_counts(output), Some((14, 1)));
    assert_eq!(test_counts("nothing"), None);
}
