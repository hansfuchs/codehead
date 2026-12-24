use super::{
    Block, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, HtmlPart, Line, Modifier, Options, Parser, Piece, Row,
    Span, Style, Tag, TagEnd, UnicodeWidthStr, code_fg, code_rows, entities, file_link, html_attr, html_parts,
    html_words, is_prose, prose_rows, table_rows, theme, wrap,
};
mod blocks;
mod details;
mod html;
mod inline;
mod tables;
use blocks::{
    end_heading, end_item, end_list, end_quote, rule, start_heading, start_html, start_item, start_list,
    start_paragraph, start_quote, task_marker,
};
use details::Folds;
use html::html_event;
use inline::{end_code, end_image, inline_code, line_break, start_code, start_image, start_link, text_event};
use pulldown_cmark::TextMergeWithOffset;
use tables::{end_table, end_table_cell, end_table_head, start_table, start_table_cell, start_table_row};

struct MarkdownState<'source> {
    markdown: &'source str,
    width: usize,
    /// The caller's prefix, 2 columns more per open fold around the render.
    prefix: Vec<Span<'static>>,
    out: Vec<Row>,
    styles: Vec<Style>,
    link: Option<String>,
    /// The link around an image.
    around_image: Option<String>,
    block: Option<Block>,
    lists: Vec<Option<u64>>,
    quote: usize,
    code: Option<(String, String)>,
    heading: bool,
    table: Option<(Vec<Vec<Vec<Piece>>>, usize)>,
    html_open: Vec<String>,
    folds: Folds<'source>,
}

/// MARKDOWN as rows.
pub(crate) fn markdown(markdown: &str, width: usize, prefix: &[Span<'static>]) -> Vec<Row> {
    render(markdown, width, prefix, None)
}

/// MARKDOWN of a PR: `<details>` is a fold, closed as on GitHub. TOGGLED: the folds (by order) the reader flipped.
pub(crate) fn markdown_folded(markdown: &str, width: usize, prefix: &[Span<'static>], toggled: &[usize]) -> Vec<Row> {
    render(markdown, width, prefix, Some(toggled))
}

/// The `<details>` of MARKDOWN at most (a tag in a code block counts too): the fold indexes are below it.
pub(crate) fn fold_count(markdown: &str) -> usize {
    markdown.to_ascii_lowercase().matches("<details").count()
}

fn render(markdown: &str, width: usize, prefix: &[Span<'static>], toggled: Option<&[usize]>) -> Vec<Row> {
    let mut state = MarkdownState {
        markdown,
        width,
        prefix: prefix.to_vec(),
        out: Vec::new(),
        styles: vec![theme::text()],
        link: None,
        around_image: None,
        block: None,
        lists: Vec::new(),
        quote: 0,
        code: None,
        heading: false,
        table: None,
        html_open: Vec::new(),
        folds: Folds::new(toggled),
    };
    let mut options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;

    // a PR's text: GitHub's alerts (`> [!NOTE]`)
    if toggled.is_some() {
        options |= Options::ENABLE_GFM;
    }

    // a text is split at each `_`, `*` and `~`: whole again, a bare URL keeps them
    let events = TextMergeWithOffset::new(Parser::new_ext(markdown, options).into_offset_iter());

    // an HTML block comes line by line, a comment or a tag can go over many
    let mut html = String::new();

    for (event, range) in events {
        if let Event::Html(text) = &event {
            html.push_str(text);
            continue;
        }

        if !html.is_empty() {
            render_event(&mut state, Event::Html(std::mem::take(&mut html).into()), range.start);
        }

        render_event(&mut state, event, range.start);
    }

    flush(&mut state);

    if let Some((language, text)) = state.code.take() {
        state.out.extend(code_rows(&text, &language, width, prefix, true, None));
    }

    details::trim_end(&mut state);

    state.out
}

fn render_event(state: &mut MarkdownState<'_>, event: Event<'_>, at: usize) {
    let style = *state.styles.last().unwrap_or(&Style::default());

    if !matches!(event, Event::Html(_) | Event::InlineHtml(_)) {
        details::default_summary(state);

        // the body of a closed fold: only its HTML is read (the tag that ends it)
        if state.folds.hidden() {
            return;
        }
    }

    match event {
        Event::Start(tag) => start_tag(state, tag, style, at),
        Event::End(tag) => end_tag(state, tag),
        Event::TaskListMarker(done) => task_marker(state, done),
        Event::Text(text) => text_event(state, &text, style),
        Event::Code(text) => inline_code(state, &text),
        Event::SoftBreak | Event::HardBreak => line_break(state),
        Event::Rule => rule(state),
        Event::Html(text) | Event::InlineHtml(text) => html_event(state, &text),
        _ => {}
    }
}

fn start_tag(state: &mut MarkdownState<'_>, tag: Tag<'_>, style: Style, at: usize) {
    match tag {
        Tag::Paragraph => start_paragraph(state, at),
        Tag::Heading { level, .. } => start_heading(state, level, at),
        Tag::BlockQuote(kind) => start_quote(state, kind, at),
        Tag::List(start) => start_list(state, start, at),
        Tag::Item => start_item(state),
        Tag::CodeBlock(kind) => start_code(state, kind, at),
        Tag::Emphasis => state.styles.push(style.add_modifier(Modifier::ITALIC)),
        Tag::Strong => state.styles.push(style.add_modifier(Modifier::BOLD)),
        Tag::Strikethrough => state.styles.push(style.add_modifier(Modifier::CROSSED_OUT)),
        Tag::Image { dest_url, .. } => start_image(state, &dest_url),
        Tag::Link { dest_url, .. } => start_link(state, &dest_url, style),
        Tag::Table(_) => start_table(state, at),
        Tag::TableHead => start_table_row(state, style, true),
        Tag::TableRow => start_table_row(state, style, false),
        Tag::TableCell => start_table_cell(state),
        Tag::HtmlBlock => start_html(state, at),
        _ => {}
    }
}

fn end_tag(state: &mut MarkdownState<'_>, tag: TagEnd) {
    match tag {
        TagEnd::Paragraph | TagEnd::HtmlBlock => flush(state),
        TagEnd::Heading(_) => end_heading(state),
        TagEnd::BlockQuote(_) => end_quote(state),
        TagEnd::List(_) => end_list(state),
        TagEnd::Item => end_item(state),
        TagEnd::CodeBlock => end_code(state),
        TagEnd::Image => end_image(state),
        TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
            state.styles.pop();
        }
        TagEnd::Link => {
            state.styles.pop();
            state.link = None;
        }
        TagEnd::TableHead => end_table_head(state),
        TagEnd::TableCell => end_table_cell(state),
        TagEnd::Table => end_table(state),
        _ => {}
    }
}

fn margin(prefix: &[Span<'static>], quote: usize, lists: usize) -> Vec<Span<'static>> {
    let mut margin = prefix.to_vec();

    for _ in 0..quote {
        margin.push(Span::styled("▎ ", theme::muted()));
    }

    if lists > 0 {
        margin.push(Span::raw("  ".repeat(lists - 1)));
    }

    margin
}

fn gap(state: &mut MarkdownState<'_>, at: usize) {
    let before = &state.markdown[..at.min(state.markdown.len())];
    let blank = before[before.trim_end().len()..].matches('\n').count() >= 2;
    let width = state.prefix.iter().map(|span| span.content.width()).sum::<usize>();

    // 0 gap below a summary: the fold's text starts under it
    if blank
        && !state.folds.text_starts(state.out.len())
        && state.out.last().is_some_and(|row| row.line.width() > width)
        && !details::ends_blank(state)
    {
        state.out.push(Row::plain(Line::from(state.prefix.clone())));
    }
}

fn flush(state: &mut MarkdownState<'_>) {
    if let Some(block) = state.block.take()
        && !block.pieces.is_empty()
    {
        state
            .out
            .extend(wrap(&block.pieces, state.width, &block.first, &block.rest));
    }
}
