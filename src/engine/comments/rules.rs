//! The rule: an agent's comment is 1 prose line inside the repo's width.

use std::sync::LazyLock;

use regex::Regex;
use unicode_width::UnicodeWidthStr;

use super::classify::Class;

/// A line of the file, its class and whether the turn (or the range) added it.
pub(super) struct Line<'text> {
    pub text: &'text str,
    pub class: Class,
    pub added: bool,
    /// Added in place of a line that was there: old for a comment's length.
    pub changed: bool,
}

/// A long comment: first added prose line, last line (0-based), prose lines, widest line, prose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    pub line: usize,
    pub last: usize,
    pub lines: usize,
    pub wide: Option<usize>,
    pub prose: String,
}

impl Finding {
    /// `4 lines`, `131 wide`, `3 lines, 131 wide`.
    pub(crate) fn size(&self) -> String {
        let lines = (self.lines > 1).then(|| format!("{} lines", self.lines));
        let wide = self.wide.map(|wide| format!("{wide} wide"));

        [lines, wide].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

/// What a repo says about its comments.
#[derive(Clone, Debug)]
pub(super) struct Limits {
    pub width: usize,
    pub tab: usize,
    /// A linter of the repo demands doc comments in this file's language: 0 doc comment judged.
    pub docs_demanded: bool,
    /// A config language (TOML, YAML, INI): a commented-out `key = value` is code.
    pub data: bool,
}

/// Directives read by tools, the comment marker included: never prose.
static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:#!|//go:\w+|//export\s+\w+$|//\s*\+build\s|//line\s|//nolint\b|///\s*<(?:reference|amd-)|",
        r"//# sourceMappingURL=|(?://\s*#|#\s?)(?:end)?region\b|#\s*(?:syntax|escape)=|",
        r"(?:<!--|///?|//!|/\*+|\*|#+|--|;+|%+|\(\*|\{-)?\s*(?:",
        r"eslint-(?:disable|enable)(?:-next-line|-line)?\b|eslint-env\b|eslint\s+[\w/@-]+:|",
        r"@ts-(?:ignore|expect-error|nocheck|check)\b|prettier-ignore\b|biome-ignore\s|deno-lint-ignore\b|",
        r"noqa\b|type:\s*ignore\b|pyright:\s|mypy:\s|ruff:\s*noqa\b|isort:\s*(?:skip|off|on)\b|",
        r"pylint:\s*(?:disable|enable)=|fmt:\s*(?:off|on|skip)\b|pragma:\s*no\s*cover\b|nosec\b|",
        r"rubocop:(?:disable|enable|todo)\b|typed:\s*\w+$|NOLINT(?:NEXTLINE)?\b|",
        r"clang-format\s+(?:on|off)\b|shellcheck\s+(?:disable|source)=|swiftlint:(?:disable|enable)\b|",
        r"swift-tools-version:|istanbul\s+ignore\b|[cv]8\s+ignore\b|cspell:|",
        r"yaml-language-server:\s*\$schema=|webpack[A-Z]\w*:|",
        r"-\*-.*-\*-|vim?:\s*(?:set\s|.*\bft=)|frozen_string_literal:\s*(?:true|false)$|(?:en)?coding[:=]\s*[\w-]+$",
        r"))",
    ))
    .expect("directive regex")
});

/// A tag line comment read by tools: `@jsx h`, `@vitest-environment jsdom`, `@Param …`.
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^@(?:[A-Z][\w-]*\b.*|[\w-]+(?:\s*[{=].*|\s+\S+)?)$").expect("tag regex"));

/// A doc section the docs tools and linters ask for: Markdown (Rust), Google, `NumPy`.
static SECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:#{1,6}\s+)?(?:Args|Arguments|Parameters|Params|Other Parameters|Returns?|Yields?|Receives|Raises|",
        r"Throws|Errors|Exceptions|Warns|Attributes|Examples?|See Also|Safety|Panics|Keyword Args)\s*:?$",
    ))
    .expect("section regex")
});

/// A paragraph tools read, in any comment: Go `Deprecated:`, a reST directive, a Perl POD command.
static PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:Deprecated:|\.\.\s+[\w-]+::|=(?:head\d|item|over|back|pod|encoding|for)\b)")
        .expect("paragraph regex")
});

/// A tag docs tools read, in any comment: YARD `@param`, Doxygen `\param`.
static TAG_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^[@\\](?:param|tparam|arg|argument|returns?|retval|raises?|throws?|exception|yields?|yieldparam|",
        r"option|example|see|sa|since|deprecated|api|type|typedef|template|overload|private|abstract|pre|post|",
        r"property|prop|member|var|field|callback|method|constructor|receiver|sample|author|version)\b",
    ))
    .expect("tag word regex")
});

/// A field line of a doc: Swift callouts, C# XML fields.
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:-\s+`[^`]+`\s*:|(?:-\s+)?(?:Parameter\s+\w+|Parameters|Returns|Throws|Precondition|Postcondition|Complexity)\s*:|",
        r"<(?:param|typeparam|returns|exception|remarks|example|value|seealso|inheritdoc)\b)",
    ))
    .expect("field regex")
});

/// A commented-out setting in a config file: `host = "0.0.0.0"`, `[server]`, `command: npm start`, `- "80:80"`.
static KEY_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^(?:\[[^\]]+\]?|[\w.-]+\s*[=:]\s*(?:"[^"]*"?|'[^']*'?|[^\s"']+)?|[\w.-]+\s*=.*|"#,
        r"[a-z_][\w.-]*\s*:(?:\s.*)?|-\s+(?:\S+|[a-z_][\w.-]*\s*:.*))$",
    ))
    .expect("key value regex")
});

/// A task marker: it opens its own comment.
static TASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:TODO|FIXME|NOTE|HACK|XXX)\b").expect("task regex"));

static LICENSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"SPDX-License-Identifier:|Copyright (?:\(c\)|©|\d{4})|@license\b").expect("license regex")
});

/// Doc comment openers: `///` `//!` `/**` `/*!` `(**` `-- |` `{- |` `---` (Lua) `#'` (R).
static DOC_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:///|//!|/\*\*(?:[^*/]|$)|/\*!|\(\*\*(?:[^*)]|$)|--\s?\||\{-\s?\||---(?:[^-]|$)|#')")
        .expect("doc marker regex")
});
static XML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[A-Za-z][^>]*>").expect("xml tag regex"));

/// The comment of LINE, its marker included: after its code (a trailing comment), trimmed.
fn raw_comment<'text>(line: &Line<'text>) -> &'text str {
    raw_line(line).trim()
}

/// LINE from its comment on: the code before a trailing comment as spaces' worth of nothing.
fn raw_line<'text>(line: &Line<'text>) -> &'text str {
    match line.class {
        Class::Trailing { at } => line
            .text
            .char_indices()
            .nth(at)
            .map_or("", |(byte, _)| &line.text[byte..]),
        _ => line.text,
    }
}

/// The comment text of LINE: without its code (a trailing comment) and its comment markers.
pub(super) fn comment_text<'text>(line: &Line<'text>) -> &'text str {
    bare(raw_comment(line))
}

/// TEXT without comment markers around it.
pub(super) fn bare(text: &str) -> &str {
    let text = text.trim();

    text.strip_prefix("<!--")
        .unwrap_or(text)
        .trim_start_matches(|symbol: char| "/*#;%!-{(\"'".contains(symbol))
        .trim_end_matches("-->")
        .trim_end_matches(|symbol: char| "*/#-})\"'".contains(symbol) || symbol.is_whitespace())
        .trim()
}

/// The comments of LINES the range added that are longer than 1 prose line or past the width.
pub(super) fn findings(lines: &[Line], limits: &Limits) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut i = 0;
    let mut code_seen = false;

    while i < lines.len() {
        if !matches!(lines[i].class, Class::Comment { .. } | Class::Trailing { .. }) {
            code_seen |= lines[i].class == Class::Code;
            i += 1;
            continue;
        }

        let end = run_end(lines, i);

        // a comment above all code: a license header can be one
        if let Some(finding) = judge(lines, i..end, !code_seen, limits) {
            found.push(finding);
        }

        code_seen |= matches!(lines[i].class, Class::Trailing { .. });
        i = end;
    }

    found
}

/// The end (exclusive) of the comment that starts at line START.
fn run_end(lines: &[Line], start: usize) -> usize {
    let mut end = start + 1;

    while end < lines.len() {
        if continues(&lines[end - 1], &lines[end]) {
            end += 1;
        } else if lines[end].class == Class::Blank
            && lines
                .get(end + 1)
                .is_some_and(|next| next.added && lines[end - 1].added && same_comment(&lines[end - 1], next))
        {
            end += 2;
        } else {
            break;
        }
    }

    end
}

/// Line NEXT goes on the comment of line ABOVE.
fn continues(above: &Line, next: &Line) -> bool {
    match (above.class, next.class) {
        (Class::Comment { .. } | Class::Trailing { .. }, Class::Comment { inside: true, .. }) => true,
        (Class::Trailing { at }, Class::Comment { .. }) => indent(next.text) == at,
        _ => same_comment(above, next),
    }
}

/// 2 comment-only lines at 1 indent; a doc opener, a doc's end or a task marker starts a new one.
fn same_comment(above: &Line, next: &Line) -> bool {
    let (Class::Comment { inside, .. }, Class::Comment { .. }) = (above.class, next.class) else {
        return false;
    };

    let new_doc = is_doc(next) && !is_doc(above);
    let doc_ended = is_doc(above) && !is_doc(next) && !above.text.trim_start().starts_with("--");

    // `//!` documents the file, the `///` under it the next item
    let header_ended = is_header(above) != is_header(next);

    !inside
        && !new_doc
        && !doc_ended
        && !header_ended
        && !TASK.is_match(comment_text(next))
        && leading(above.text) == leading(next.text)
}

/// A doc comment by its grammar or its marker (many grammars scope docs as plain comments).
fn is_doc(line: &Line) -> bool {
    matches!(line.class, Class::Comment { doc: true, .. }) || DOC_MARKER.is_match(line.text.trim_start())
}

fn is_header(line: &Line) -> bool {
    line.text.trim_start().starts_with("//!")
}

/// LINE is a top-level declaration: a plain comment right above it is a Go doc.
fn declares(line: Option<&Line>) -> bool {
    line.is_some_and(|line| {
        ["func ", "type ", "var ", "const ", "package "]
            .iter()
            .any(|keyword| line.text.starts_with(keyword))
    })
}

fn leading(text: &str) -> &str {
    &text[..text.len() - text.trim_start().len()]
}

fn indent(text: &str) -> usize {
    leading(text).chars().count()
}

/// The finding of the comment on lines RANGE. FIRST: the file's first comment (a license).
fn judge(lines: &[Line], range: std::ops::Range<usize>, first: bool, limits: &Limits) -> Option<Finding> {
    let run = &lines[range.clone()];
    let doc = is_doc(&run[0]) || (limits.docs_demanded && declares(lines.get(range.end)));
    if exempt_run(lines, &range, first) || (doc && limits.docs_demanded) {
        return None;
    }

    let kinds = kinds(run, doc, limits.data);
    let prose: Vec<usize> = (0..run.len()).filter(|&i| kinds[i] == Kind::Prose).collect();
    let added: Vec<usize> = prose
        .iter()
        .copied()
        .filter(|&i| run[i].added && !run[i].changed)
        .collect();
    let old = prose.len() - added.len();
    let long = prose.len() > 1 && !added.is_empty() && old <= 1;
    let wide = run
        .iter()
        .zip(&kinds)
        .filter(|(line, kind)| line.added && **kind != Kind::Code && overflows(line, limits))
        .map(|(line, _)| width(line.text, limits.tab))
        .max();
    if !long && wide.is_none() {
        return None;
    }

    let line = range.start + added.first().copied().unwrap_or_else(|| first_added(run));
    let text: Vec<&str> = prose.iter().map(|&i| comment_text(&run[i])).collect();

    Some(Finding {
        line,
        last: range.end - 1,
        lines: if long { prose.len() } else { 1 },
        wide,
        prose: collapse(&text.join(" ")),
    })
}

fn first_added(run: &[Line]) -> usize {
    run.iter().position(|line| line.added).unwrap_or(0)
}

/// Comments for tools and the law: a license header, a cgo preamble, nested blocks grammars misread.
fn exempt_run(lines: &[Line], range: &std::ops::Range<usize>, first: bool) -> bool {
    let run = &lines[range.clone()];
    let next_code = lines[range.end..].iter().find(|line| line.class != Class::Blank);

    (first && run.iter().any(|line| LICENSE.is_match(line.text)))
        || next_code.is_some_and(|line| line.text.trim() == "import \"C\"")
        || run.iter().any(|line| {
            line.text.matches("/*").count() > 1
                || (matches!(line.class, Class::Comment { inside: true, .. }) && line.text.contains("/*"))
        })
}

/// What a line of a comment is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Prose,
    /// Code in a doc (a fence, a prompt) or a commented-out setting: 0 width finding.
    Code,
    /// Markers, blanks, tags, fields and directives: read by tools.
    Tool,
}

/// The kind of each line of RUN.
fn kinds(run: &[Line], doc: bool, data: bool) -> Vec<Kind> {
    let mut reader = Reader {
        file: File { doc, data },
        ..Reader::default()
    };

    run.iter().map(|line| reader.kind(line)).collect()
}

/// Reads a comment top-down: a section or tag holds the lines under it.
#[derive(Default)]
struct Reader {
    file: File,
    fenced: bool,
    /// In a section: Some(true) right under its heading, where a blank line does not end it.
    section: Option<bool>,
    /// The column of the last tag: deeper lines go on it.
    field: Option<usize>,
    /// In a multi-line C# XML field.
    xml: bool,
    /// Lines held by the tag above so far.
    continued: usize,
}

/// What the comment is in: a doc comment, a config file.
#[derive(Default)]
struct File {
    doc: bool,
    data: bool,
}

impl Reader {
    fn kind(&mut self, line: &Line) -> Kind {
        let text = comment_text(line);

        if self.file.doc && text.starts_with("```") {
            self.fenced = !self.fenced;
            return Kind::Code;
        }

        if self.fenced
            || (self.file.doc
                && ["$ ", ">>>", "...", "iex>"]
                    .iter()
                    .any(|prompt| text.starts_with(prompt)))
        {
            return Kind::Code;
        }

        if self.xml {
            self.xml = !text.contains("</");
            return Kind::Tool;
        }

        let xml = text.starts_with('<') && FIELD.is_match(text);

        if !xml && !XML_TAG.replace_all(text, "").chars().any(char::is_alphanumeric) {
            self.blank();
            return Kind::Tool;
        }

        if (text.len() > 1 && text.starts_with('|') && text.ends_with('|') && text[1..text.len() - 1].contains('|'))
            || self.held(content_column(line))
            || self.opens(line, text)
        {
            return Kind::Tool;
        }

        if self.file.data && KEY_VALUE.is_match(text) {
            return Kind::Code;
        }

        Kind::Prose
    }

    /// A blank line ends a section's paragraph and a tag.
    fn blank(&mut self) {
        if self.section == Some(false) {
            self.section = None;
        }

        self.field = None;
    }

    /// The line at COLUMN goes on the section or tag above it.
    fn held(&mut self, column: usize) -> bool {
        if let Some(fresh) = self.section.as_mut() {
            *fresh = false;
            return true;
        }

        // a continuation is indented 2+ columns deeper than its tag; past 2 lines it is prose again
        let deeper = self.field.is_some_and(|field| column >= field + 2);

        if !deeper {
            self.field = None;
            return false;
        }

        self.continued += 1;
        self.continued <= 2
    }

    /// LINE (TEXT) opens a section or is a line for tools.
    fn opens(&mut self, line: &Line, text: &str) -> bool {
        if (self.file.doc && SECTION.is_match(text)) || PARAGRAPH.is_match(text) {
            self.section = Some(true);
            return true;
        }

        let xml = text.starts_with('<') && FIELD.is_match(text);
        let holds =
            xml || (self.file.doc && (text.starts_with(':') || FIELD.is_match(text))) || TAG_WORD.is_match(text);
        let tag = holds || (text.starts_with('@') && (self.file.doc || TAG.is_match(text)));

        // an unknown tag (`@note`) is for tools, the prose under it is not
        self.field = holds.then(|| content_column(line));
        self.continued = 0;
        self.xml = xml && !text.contains("</") && !text.ends_with("/>");

        tag || DIRECTIVE.is_match(raw_comment(line)) || matches!(text, "=begin" | "=end" | "=cut")
    }
}

/// The char column where LINE's comment text starts, after its indent and markers.
fn content_column(line: &Line) -> usize {
    raw_line(line)
        .chars()
        .position(|symbol| !symbol.is_whitespace() && !"/*#;%!".contains(symbol))
        .unwrap_or(0)
}

/// LINE's comment takes it past the width, by more than a URL or a path at its end.
fn overflows(line: &Line, limits: &Limits) -> bool {
    if width(line.text, limits.tab) <= limits.width || DIRECTIVE.is_match(raw_comment(line)) {
        return false;
    }

    let (fits, rest) = split_at_width(line.text, limits);
    if let Class::Trailing { at } = line.class
        && at >= fits.chars().count()
    {
        // the code alone is past the width: a code problem, not a comment's
        return false;
    }

    let token_start = fits.rfind(char::is_whitespace).map_or(0, |byte| byte + 1);

    let past = format!("{}{rest}", &fits[token_start..]);

    past.contains(char::is_whitespace) || !past.contains('/')
}

/// TEXT split where its width reaches the limit.
fn split_at_width<'text>(text: &'text str, limits: &Limits) -> (&'text str, &'text str) {
    let mut used = 0;

    for (byte, symbol) in text.char_indices() {
        used += if symbol == '\t' {
            limits.tab
        } else {
            symbol.to_string().width()
        };

        if used > limits.width {
            return text.split_at(byte);
        }
    }

    (text, "")
}

/// Columns of TEXT: Unicode width, a tab TAB columns.
pub(super) fn width(text: &str, tab: usize) -> usize {
    text.split('\t').map(UnicodeWidthStr::width).sum::<usize>() + text.matches('\t').count() * tab
}

/// TEXT's words with 1 space between them.
pub(super) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
