use super::*;

fn text(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            let line: String = row.line.spans.iter().map(|span| span.content.as_ref()).collect();

            line.trim_end().to_string()
        })
        .collect()
}

/// A review bot's comment: a paragraph, a fold with a prompt in a fence, links below.
const BOT: &str = "**Assessment:** `Major`\n<details>\n<summary><b>Prompt for AI Agent 🤖 </b></summary>\n\n```mdx\nThis is a comment.\n\n    *Api Mismatch: A valid asctime-form HTTP date has no `GMT`, so this rejects that value.\n```\n</details>\n\n<a href='https://x.io/up'>👍</a> | <a href='https://x.io/down'>👎</a>";

#[test]
fn a_fold_is_closed_until_the_reader_toggles_it() {
    let closed = markdown_folded(BOT, 60, &[], &[]);

    assert_eq!(
        text(&closed),
        ["Assessment: Major", "", "▶ Prompt for AI Agent 🤖", "", "👍 | 👎"]
    );
    assert_eq!(
        closed.iter().map(|row| row.fold).collect::<Vec<_>>(),
        [None, None, Some(0), None, None]
    );

    let open = text(&markdown_folded(BOT, 60, &[], &[0]));

    assert_eq!(open[2], "▼ Prompt for AI Agent 🤖");
    assert!(open[3].starts_with("   mdx"), "the text 2 columns in, 0 gap: {open:#?}");
    assert_eq!(open.last().map(String::as_str), Some("👍 | 👎"));
    assert_eq!(open[open.len() - 2], "", "a gap below the fold: {open:#?}");
}

#[test]
fn prose_in_a_fence_wraps_at_words_under_its_indent() {
    let open = text(&markdown_folded(BOT, 60, &[], &[0]));
    let at = open.iter().position(|line| line.contains("*Api Mismatch")).unwrap();

    assert!(!open.join("\n").contains('↪'), "{open:#?}");
    assert!(open[at].starts_with("       *Api"), "{open:#?}");
    assert!(
        open[at + 1].starts_with("       ") && !open[at + 1].trim().is_empty(),
        "the next row under the indent: {open:#?}"
    );

    // code keeps its mark: a row that goes on is 0 new line
    let code = format!("```rust\nlet value = {};\n```", "call(argument, argument), ".repeat(6));

    assert!(text(&markdown_folded(&code, 40, &[], &[])).join("\n").contains('↪'));
}

#[test]
fn every_other_view_renders_as_before() {
    let rows = markdown(BOT, 60, &[]);
    let lines = text(&rows);

    assert!(rows.iter().all(|row| row.fold.is_none()));
    assert!(
        !lines.join("\n").contains('▶') && !lines.join("\n").contains('▼'),
        "{lines:#?}"
    );
    assert!(lines.contains(&"Prompt for AI Agent 🤖".to_string()), "{lines:#?}");
    assert!(lines.join("\n").contains('↪'), "a fence wraps as code: {lines:#?}");
}

#[test]
fn the_open_attribute_starts_a_fold_open() {
    let md = "<details open>\n<summary>Notes</summary>\n\ninside\n\n</details>";

    assert_eq!(text(&markdown_folded(md, 40, &[], &[])), ["▼ Notes", "  inside"]);
    assert_eq!(text(&markdown_folded(md, 40, &[], &[0])), ["▶ Notes"]);
}

#[test]
fn folds_in_a_fold_keep_their_index() {
    let md = "<details>\n<summary>outer</summary>\n\n<details>\n<summary>inner</summary>\n\ndeep\n\n</details>\n\n</details>\n\n<details>\n<summary>next</summary>\n\nlast\n\n</details>";

    assert_eq!(text(&markdown_folded(md, 40, &[], &[])), ["▶ outer", "▶ next"]);
    assert_eq!(
        text(&markdown_folded(md, 40, &[], &[0])),
        ["▼ outer", "  ▶ inner", "", "▶ next"]
    );

    let rows = markdown_folded(md, 40, &[], &[0, 1, 2]);

    assert_eq!(
        text(&rows),
        ["▼ outer", "  ▼ inner", "    deep", "", "▼ next", "  last"]
    );
    assert_eq!(rows[4].fold, Some(2));
    assert_eq!(fold_count(md), 3);
}

#[test]
fn a_fold_without_a_summary_or_an_end() {
    assert_eq!(
        text(&markdown_folded(
            "<details>\n\nhidden\n\n</details>\n\nafter",
            40,
            &[],
            &[]
        )),
        ["▶ Details", "", "after"]
    );

    // 0 end: the rest of the text is the fold's
    assert_eq!(
        text(&markdown_folded(
            "before\n\n<details><summary>more</summary>\n\nrest",
            40,
            &[],
            &[]
        )),
        ["before", "", "▶ more"]
    );

    // a tag in a code block is text
    let lines = text(&markdown_folded("```html\n<details>\n```", 40, &[], &[]));

    assert!(lines.join("\n").contains("<details>"), "{lines:#?}");
}

#[test]
fn a_pr_text_shows_alerts_and_links_images_without_alt_text() {
    let md = "> [!WARNING]\n> breaks the API\n\n<img src=\"https://x.dev/shot.png\" width=\"600\"> <img src=\"https://x.dev/icon.png\" width=\"16\">";
    let rows = markdown_folded(md, 60, &[], &[]);
    let lines = text(&rows);

    assert_eq!(lines[..2], ["▎ Warning", "▎ breaks the API"], "{lines:#?}");
    assert_eq!(lines.last().map(String::as_str), Some("[image]"), "{lines:#?}");
    assert!(
        rows.iter()
            .any(|row| row.links.iter().any(|link| link.2 == "https://x.dev/shot.png")),
        "the image opens on a click"
    );

    // every other view: the alert's mark is text, 0 image row
    let lines = text(&markdown(md, 60, &[]));

    assert!(lines[0].contains("[!WARNING]"), "{lines:#?}");
    assert!(!lines.iter().any(|line| line.contains("[image]")), "{lines:#?}");
}

#[test]
fn a_suggestion_of_a_pr_reads_as_added_lines() {
    let md = "```suggestion\nlet total = 1;\n```";
    let added = theme::pal().success();

    let colors = |rows: &[Row]| {
        rows.iter()
            .flat_map(|row| row.line.spans.iter())
            .filter(|span| span.content.contains("total"))
            .map(|span| span.style.fg)
            .collect::<Vec<_>>()
    };

    assert_eq!(colors(&markdown_folded(md, 60, &[], &[])), [Some(added)]);
    assert_ne!(colors(&markdown(md, 60, &[])), [Some(added)]);
}

#[test]
fn a_comment_or_a_tag_over_many_lines_is_no_text() {
    let page = "<!--\nThanks for the PR\n-->\n\nfixes it\n\n<div\n  class=\"x\">\nin\n</div>\n\nend";
    let shown = text(&markdown_folded(page, 60, &[], &[])).join("|");

    assert!(
        !shown.contains("Thanks") && !shown.contains("-->") && !shown.contains("class"),
        "{shown}"
    );
    assert!(
        shown.contains("fixes it") && shown.contains("in") && shown.contains("end"),
        "{shown}"
    );
}

#[test]
fn a_suggestion_keeps_its_tabs() {
    let rows = text(&markdown_folded("```suggestion\n\tgo()\n```", 60, &[], &[]));

    assert!(rows.iter().any(|row| row.contains("    go()")), "{rows:?}");
}
