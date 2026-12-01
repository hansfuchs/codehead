use super::{rows, rows_max};

#[test]
fn breaks_between_words() {
    let wrapped = rows("ship gate: bench runs: binary_size. Ship anyway?", 20);

    assert_eq!(wrapped, ["ship gate: bench", "runs: binary_size.", "Ship anyway?"]);
}

#[test]
fn breaks_a_long_word_hard() {
    let wrapped = rows("abcdefghij xy", 4);

    assert_eq!(wrapped, ["abcd", "efgh", "ij", "xy"]);
}

#[test]
fn keeps_lines_and_empty_lines() {
    let wrapped = rows("head\n\n  item one", 8);

    assert_eq!(wrapped, ["head", "", "  item", "  one"]);
}

#[test]
fn zero_width_gives_zero_rows() {
    let wrapped = rows("text", 0);

    assert_eq!(wrapped, Vec::<String>::new());
}

#[test]
fn max_rows_end_in_an_ellipsis() {
    let wrapped = rows_max("one two three four", 9, 2);

    assert_eq!(wrapped, ["one two", "three…"]);
}
