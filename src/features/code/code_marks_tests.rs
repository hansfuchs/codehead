use super::*;

const CODE: &str = "use std::io;\n\nfn main() {\n    let name = read_name();\n\n    greet(&name);\n}\n\nfn greet(name: &str) {\n    println!(\"hello {name}, how are you today and tomorrow\");\n}\n";

fn screen(rows: &[&str]) -> Buffer {
    Buffer::with_lines(rows.iter().copied())
}

fn rows(buf: &Buffer, name: &str) -> Vec<Vec<(u16, u32)>> {
    find(buf, buf.area, Path::new(name), &Text::new(CODE))
        .into_iter()
        .map(|seen| seen.rows)
        .collect()
}

#[test]
fn lines_are_found_behind_numbers_guides_and_wraps() {
    let helix = screen(&[
        "  3  fn main() {                        ",
        "  4  ╎   let name = read_name();  ● note",
        "  5                                     ",
        "  6  ╎   greet(&name);                  ",
        "  7  }                                  ",
        "  8                                     ",
        "  9  fn greet(name: &str) {             ",
        " 10  ╎   println!(\"hello {name}, how are",
        "     ↪ you today and tomorrow\");        ",
        " 11  }                                  ",
        " NOR   src/main.rs            1 sel 3:1 ",
    ]);

    let found = rows(&helix, "/repo/src/main.rs");

    assert_eq!(
        found,
        [vec![
            (0, 3),
            (1, 4),
            (2, 5),
            (3, 6),
            (4, 7),
            (5, 8),
            (6, 9),
            (7, 10),
            (8, 10),
            (9, 11)
        ]]
    );
}

#[test]
fn a_file_of_the_same_name_or_0_name_is_not_marked() {
    let other = screen(&["  1 mod a;", "  2 mod b;", "  3 mod c;", " src/main.rs"]);
    let unnamed = screen(&[
        "use std::io;",
        "",
        "fn main() {",
        "    let name = read_name();",
        " [No Name]",
    ]);

    assert_eq!(rows(&other, "/repo/src/main.rs").len(), 0);
    assert_eq!(rows(&unnamed, "/repo/src/main.rs").len(), 0);
}

#[test]
fn every_split_is_found_on_its_own() {
    let split = screen(&[
        "fn main() {               │use std::io;             ",
        "    let name = read_name()│                         ",
        "                          │fn main() {              ",
        "    greet(&name);         │    let name = read_name(",
        " main.rs                  │ main.rs                 ",
    ]);

    let found = find(&split, split.area, Path::new("main.rs"), &Text::new(CODE));

    assert_eq!(found.iter().map(|seen| seen.x).collect::<Vec<_>>(), [0, 27]);
    assert_eq!(found[1].rows, [(0, 1), (1, 2), (2, 3), (3, 4)]);
    assert_eq!(found[0].status, 4);
}

#[test]
fn an_edit_names_its_lines() {
    let edit = |first, last, added, removed| Edit {
        first,
        last,
        added,
        removed,
    };

    assert_eq!(changed("a\nb\nc\n", "a\nx\ny\nc\n"), edit(2, 3, 2, 1));
    assert_eq!(changed("a\nb\nc\n", "a\nc\n"), edit(2, 2, 0, 1));
    assert_eq!(changed("", "a\nb\n"), edit(1, 2, 2, 0));
    assert_eq!(changed("a\na\n", "a\na\na\n"), edit(3, 3, 1, 0));
}
