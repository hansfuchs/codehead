use super::*;

fn text(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row.line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn html_tags_are_hidden_their_text_and_links_stay() {
    // a bot's table (Vercel): inline HTML in the cells
    let md = "| Project | Updated |\n| :--- | :----- |\n| <a href=\"https://v.com/p\"><sup><img src=\"https://v.com/a.png\" width=\"16\" alt=\"\" /></sup></a> [codehead](https://v.com/c) | <relative-time datetime=\"2026\">Nov 24, 2026 11:56am UTC</relative-time> |";
    let rows = markdown(md, 80, &[]);
    let lines = text(&rows).join("\n");

    assert!(!lines.contains('<') && !lines.contains("src="), "{lines}");
    assert!(
        lines.contains("codehead") && lines.contains("Nov 24, 2026 11:56am UTC"),
        "{lines}"
    );

    // an HTML block: tags out, <br> / </p> new rows, entities decoded, comments gone, <a> a link
    let md = "<!-- hidden -->\n<p align=\"center\">Hello &amp; <b>bye</b><br>next <a href=\"https://x.io\">site</a></p>\n\nafter";
    let rows = markdown(md, 80, &[]);
    let lines = text(&rows);

    assert_eq!(
        lines
            .iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect::<Vec<_>>(),
        ["Hello & bye", "next site", "after"],
        "{lines:#?}"
    );
    assert!(
        rows.iter()
            .any(|row| row.links.iter().any(|link| link.2 == "https://x.io")),
        "the <a> text links"
    );

    // an image with alt text: as a Markdown image; a component name in prose: text
    let lines = text(&markdown(
        "see <img src=\"x.png\" alt=\"logo\"> and the <Button> component",
        80,
        &[],
    ))
    .join("\n");

    assert_eq!(lines, "see [image: logo] and the <Button> component");
}

#[test]
fn empty_list_items_show_their_marker() {
    let lines = text(&markdown("1. a\n2. \n3. c", 40, &[]));

    assert_eq!(
        lines
            .iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect::<Vec<_>>(),
        ["1. a", "2.", "3. c"],
        "{lines:#?}"
    );
}

#[test]
fn long_code_lines_wrap_at_word_ends_with_a_mark() {
    let md = "```md\n# HOME REPO\n- home repo: `~/projects/doinstruct/bonfire`. Its rules (notes, other repos): @~/projects/doinstruct/bonfire/AGENTS.md\n```";
    let rows = markdown(md, 50, &[]);
    let lines = text(&rows);

    // head row, the short line, the long line on several rows: 0 chars lost
    assert!(lines.len() > 3, "{lines:#?}");
    assert!(lines[2].starts_with(" - home repo:"), "{lines:#?}");
    assert!(lines[3..].iter().all(|line| line.starts_with(" ↪ ")), "{lines:#?}");

    let joined: String = lines[2..]
        .iter()
        .flat_map(|line| line.trim_start().trim_start_matches("↪ ").chars())
        .filter(|ch| !ch.is_whitespace())
        .collect();

    assert!(joined.ends_with("@~/projects/doinstruct/bonfire/AGENTS.md"), "{joined}");

    // breaks after a space or a separator, 0 cut inside `repo:`
    assert!(
        lines[2].trim_end().ends_with(['.', ' ', '/', ',', ':', ')', '`']) || lines[2].trim_end().ends_with("bonfire"),
        "{lines:#?}"
    );

    // every row as wide as the block
    let width = rows[0].line.width();

    assert!(rows.iter().all(|row| row.line.width() == width), "{lines:#?}");

    // the copy button copies the source lines, 0 marks
    assert_eq!(
        rows[0].copies[0].2,
        "# HOME REPO\n- home repo: `~/projects/doinstruct/bonfire`. Its rules (notes, other repos): @~/projects/doinstruct/bonfire/AGENTS.md"
    );
}

#[test]
fn wrap_code_breaks_hard_without_a_word_end() {
    let chars: Vec<(Color, char)> = "abcdefghijklmnopqrstuvwxyz"
        .chars()
        .map(|color| (Color::Reset, color))
        .collect();
    let segs = wrap_code(&chars, 10);

    assert_eq!(segs, [0..10, 10..18, 18..26]);
}

#[test]
fn inline_code_of_an_existing_file_is_a_file_link() {
    let dir = std::env::temp_dir().join(format!("codehead-filelink-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plan.md");

    std::fs::write(&file, "x").unwrap();
    let abs = file.display().to_string();

    assert_eq!(file_link(&abs), Some(format!("file://{abs}")));
    assert_eq!(file_link(&format!("{abs}:12")), Some(format!("file://{abs}#L12")));
    assert_eq!(file_link("cargo test"), None);
    assert_eq!(file_link(&dir.display().to_string()), None, "a dir: 0 link");
    assert_eq!(file_link("/no/such/file.rs"), None);

    let rows = markdown(&format!("see `{abs}:3` and `cargo test`"), 200, &[]);

    assert_eq!(rows[0].links.len(), 1);
    assert!(rows[0].links[0].2.ends_with("plan.md#L3"));
    assert!(
        rows[0].copies.iter().any(|copy| copy.2 == "cargo test"),
        "plain code still copies"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn inline_code_has_a_background_links_do_not() {
    let rows = markdown("run `bun run link-branch` or see [docs](https://x.dev) now", 80, &[]);

    // per cell: (char, bg)
    let cells: Vec<(char, Option<Color>)> = rows[0]
        .line
        .spans
        .iter()
        .flat_map(|span| span.content.chars().map(move |ch| (ch, span.style.bg)))
        .collect();

    let text: String = cells.iter().map(|cell| cell.0).collect();
    let at = text.find("bun run link-branch").unwrap();
    let code = &cells[at..at + "bun run link-branch".len()];

    assert!(
        code.iter().all(|cell| cell.1 == Some(theme::pal().surface0)),
        "every cell, spaces too: {code:?}"
    );
    assert_eq!(cells[at - 1].1, None, "0 bg before the code");

    let link = text.find("docs").unwrap();

    assert_eq!(cells[link].1, None, "a link: 0 bg");
}

#[test]
fn wraps_lists_code_and_links() {
    let md = "Some **bold** text that wraps here.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n\nsee [docs](https://x.dev) now";
    let rows = markdown(md, 20, &[Span::raw("  ")]);
    let lines = text(&rows);

    assert_eq!(lines[0], "  Some bold text");
    assert!(lines.contains(&"  • one".to_string()), "{lines:?}");
    assert!(lines.iter().any(|line| line.contains("fn main() {}")), "{lines:?}");

    let link = rows.iter().find_map(|row| row.links.first().cloned()).unwrap();

    assert_eq!(link.2, "https://x.dev");
    assert!(rows.iter().all(|row| row.line.width() <= 20), "{lines:?}");
}

#[test]
fn line_breaks_blank_lines_and_tables() {
    // a source line break stays, a list right below a line: 0 blank row
    let lines = text(&markdown("※ SUMMARY\nDONE. it works.\n\n✱ INFO\n- a\n- b", 40, &[]));

    assert_eq!(lines, vec!["※ SUMMARY", "DONE. it works.", "", "✱ INFO", "• a", "• b"]);

    let md = "| # | change | effect |\n|---|---|---|\n| 1 | a long change text here | short |";
    let rows = markdown(md, 30, &[Span::raw("  ")]);
    let lines = text(&rows);

    assert_eq!(lines[0], "  # │ change          │ effect");
    assert!(lines[1].starts_with("  ──┼─"), "{lines:?}");
    assert_eq!(lines[2], "  1 │ a long change   │ short");
    assert_eq!(lines[3], "    │ text here       │");
    assert!(rows.iter().all(|row| row.line.width() <= 30), "{lines:?}");
}

#[test]
fn glued_pieces_wrap_together() {
    let lines = text(&markdown("now uses `bun x:install`.", 20, &[]));

    assert_eq!(lines, vec!["now uses bun", "x:install."]);
}

#[test]
fn long_words_cut() {
    let rows = plain("abcdefghijklmnop", 6, theme::text(), &[]);

    assert_eq!(text(&rows), vec!["abcdef", "ghijkl", "mnop"]);
}

fn links_of(text: &str) -> Vec<String> {
    let mut links: Vec<String> = markdown(text, 80, &[])
        .into_iter()
        .flat_map(|row| row.links)
        .map(|(_, _, url)| url)
        .collect();

    links.dedup();
    links
}

#[test]
fn a_link_is_the_whole_url() {
    assert_eq!(links_of("at https://x.com/~user now"), ["https://x.com/~user"]);
    assert_eq!(links_of("at https://x.dev/_next/a_b, ok"), ["https://x.dev/_next/a_b"]);
    assert_eq!(
        links_of("(see https://en.wikipedia.org/wiki/Foo_(bar))"),
        ["https://en.wikipedia.org/wiki/Foo_(bar)"]
    );
    assert_eq!(
        links_of("[![CI](badge.svg) build](https://ci.example)"),
        ["https://ci.example"]
    );
    assert_eq!(links_of("![CI](badge.svg)"), ["badge.svg"]);
}
