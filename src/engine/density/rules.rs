//! The blank-line rules, by indentation and a few words: 0 parser per language. A body is the
//! lines deeper than its opening line; its statements are the lines at its own indent, plus the
//! lines that go on from them (deeper lines, closers, continuations).

use std::sync::LazyLock;

use regex::Regex;

/// Where a blank line is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    AfterBlock,
    BeforeBlock,
    AfterSetup,
    AboveComment,
    BeforeResult,
    /// A blank line too many: a guard stays under the line that sets its variable.
    AboveGuard,
}

impl Rule {
    pub(crate) fn about(self) -> &'static str {
        match self {
            Rule::AfterBlock => "after the block",
            Rule::BeforeBlock => "before the block",
            Rule::AfterSetup => "after the setup lines",
            Rule::AboveComment => "above the comment that opens the group",
            Rule::BeforeResult => "before the result",
            Rule::AboveGuard => "to remove: a guard stays under the line that sets its variable",
        }
    }
}

/// A blank line missing above LINE (0-based); `AboveGuard`: 1 too many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) line: usize,
    pub(crate) rule: Rule,
}

/// 1 line of the file: its text, added by the agent, starts inside a string.
pub(crate) struct Line<'a> {
    pub(crate) text: &'a str,
    pub(crate) added: bool,
    pub(crate) masked: bool,
}

struct Unit {
    start: usize,
    head: usize,
    end: usize,
    gap: bool,
    comment: bool,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("density regex")
}

// `end`, `fi` … as a closer only: `done();`, `end = 3;` are statements
static CLOSE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(\}|\)|\]|(end|fi|done|esac)(\s*$|\s*;|\s*\)|\s+[|<>&]))"));
static CONT: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(else\b|elif\b|elsif\b|except\b|finally\b|catch\b|\?|&&|\|\||\+\s|:\s)"));
static OPEN_END: LazyLock<Regex> = LazyLock::new(|| regex(r"(\(|\[|,|=|=>|&&|\|\||\+|\\)$"));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(//|#([^\[!]|$)|/\*|\*(\s|/|$)|--\s)"));
static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(#\[|@[A-Za-z])"));
static KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^((pub(\([^)]*\))?|async|unsafe|export|default|static|private|public|protected|internal|override|suspend|inline|abstract|open)\s+)*(if|for|while|loop|match|switch|try|do|with|unless|until|foreach|select|using|lock|synchronized|guard|repeat|begin|def|fn|function|class|struct|enum|trait|interface|impl|func|fun|mod|object)\b",
    )
});
static NOT_DECL: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(return|if|for|while|throw|yield|await|echo|else|case|const\s+fn|static\s+fn)\b"));
static DECL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(let|const|var|val|auto|final|local|my|import)\s|^[A-Za-z_$][\w.$]*(\s*,\s*[A-Za-z_$][\w.$]*)*\s*:=|^[\w<>\[\],.?]+\s+[a-z_]\w*\s*(=([^=]|$)|;)",
    )
});
// an assignment sets up like a declaration where 0 keyword declares (Python, shell, Ruby): in a
// language of `;` it is a step
static ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^[A-Za-z_$][\w.$]*(\[[^\]]*\])?(\s*,\s*[A-Za-z_$][\w.$]*)*\s*([-+*/|&^%]|<<|>>)?=([^=]|$)")
});
static ITEMS: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^((pub(\([^)]*\))?|export|default|abstract|final|sealed|data|private|public|protected|internal|open|unsafe|declare)\s+)*(impl|trait|class|struct|interface|mod|object|enum|namespace|module|union|extension|protocol)\b",
    )
});
// a line that ends with `{` alone is no block: `Foo {` (a struct literal), `f(|| {` (a call)
static BLOCK_END: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^((unsafe|async(\s+move)?|'?\w+:)\s*)?\{$|(:|\bthen|\bdo|\bdo\s*\|[^|]*\|)$"));
// a function head: `fn`, `def` …, a method `draw(t: number) {`, the `) -> T {` of a long signature
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^((pub(\([^)]*\))?|async|unsafe|const|export|default|static|private|public|protected|internal|override|suspend|inline|abstract|open|final)\s+)*(fn|def|func|function|fun)\b|^\)|^[\w$#<>\[\], ]*[\w$#]\s*(<[^>]*>)?\([^;]*\)[^;=]*\{$",
    )
});
static CONTROL: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(\}\s*)?(if|for|while|switch|catch|with|else|match|loop|do|until|unless)\b"));
static ARM: LazyLock<Regex> = LazyLock::new(|| regex(r"^(case|default|when)\b"));
static RETURN: LazyLock<Regex> = LazyLock::new(|| regex(r"^return\b"));
static GO_ERR: LazyLock<Regex> = LazyLock::new(|| regex(r"^if\s+(err\b|.*;\s*err\s*!=)"));
static ERR: LazyLock<Regex> = LazyLock::new(|| regex(r"\berr\b"));
// a 1-line early exit: `if (!rows.length) return;`, `if not rows: return`, `[ -z "$x" ] && return 1`
static GUARD: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^if\b.*\b(return|continue|break|throw|raise|exit)\b|(&&|\|\|)\s*(return|exit)\b"));
static IF: LazyLock<Regex> = LazyLock::new(|| regex(r"^if\b"));
static EXIT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(return|continue|break|throw|raise|exit)\b"));
// a string, except shell's "$x": the words of the guard's own code only
static STRING: LazyLock<Regex> = LazyLock::new(|| regex(r#""[^"$]*"|'[^']*'|`[^`$]*`"#));
static WORD: LazyLock<Regex> = LazyLock::new(|| regex(r"[A-Za-z_$][\w$]*"));

fn indent(line: &Line) -> usize {
    if line.masked {
        return usize::MAX;
    }

    line.text
        .chars()
        .take_while(|char| char.is_whitespace())
        .map(|char| if char == '\t' { 4 } else { 1 })
        .sum()
}

fn blank(line: &Line) -> bool {
    !line.masked && line.text.trim().is_empty()
}

fn head<'a>(line: &Line<'a>) -> &'a str {
    line.text.trim()
}

fn continues(text: &str) -> bool {
    // `{` alone: the body of a multi-line condition (rustfmt), Allman braces
    CLOSE.is_match(text)
        || CONT.is_match(text)
        || text.starts_with('{')
        || (text.starts_with('.') && !text.starts_with(".."))
}

/// The blank lines missing in LINES, the agent's added lines only, top to bottom.
pub(crate) fn findings(lines: &[Line]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut at = 0;

    while at < lines.len() {
        if blank(&lines[at]) || lines[at].masked {
            at += 1;
            continue;
        }

        let depth = indent(&lines[at]);
        let mut end = at + 1;

        while end < lines.len() && (blank(&lines[end]) || indent(&lines[end]) > depth || closes(&lines[end], depth)) {
            end += 1;
        }

        let mut body_end = end;

        while body_end > at + 1 && (blank(&lines[body_end - 1]) || closes(&lines[body_end - 1], depth)) {
            body_end -= 1;
        }

        check(lines, at + 1, body_end, &mut out);
        at = end;
    }

    out.sort_by_key(|finding| finding.line);
    out.dedup_by_key(|finding| finding.line);

    out
}

fn closes(line: &Line, depth: usize) -> bool {
    indent(line) == depth && CLOSE.is_match(head(line))
}

/// The body in lines START..END: its statements, the rules between them, its child bodies.
fn check(lines: &[Line], start: usize, end: usize, out: &mut Vec<Finding>) {
    let Some(depth) = (start..end)
        .filter(|&i| !blank(&lines[i]))
        .map(|i| indent(&lines[i]))
        .min()
        .filter(|&depth| depth != usize::MAX)
    else {
        return;
    };

    let units = units(lines, start, end, depth, out);
    let opener = (0..start)
        .rev()
        .find(|&i| !blank(&lines[i]))
        .map_or("", |i| head(&lines[i]));

    // items of an impl, a class …: their order and spacing are the formatter's
    if !ITEMS.is_match(opener) {
        judge(
            lines,
            &units,
            FUNCTION.is_match(opener) && !CONTROL.is_match(opener),
            out,
        );
    }
}

fn units(lines: &[Line], start: usize, end: usize, depth: usize, out: &mut Vec<Finding>) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut at = start;
    let mut gap = false;

    while at < end {
        if blank(&lines[at]) {
            gap = true;
            at += 1;
            continue;
        }

        if indent(&lines[at]) != depth {
            at += 1;
            continue;
        }

        let first = at;

        while at < end && !blank(&lines[at]) && indent(&lines[at]) == depth && note_line(head(&lines[at])) {
            at += 1;
        }

        if at >= end || blank(&lines[at]) {
            units.push(Unit {
                start: first,
                head: first,
                end: at - 1,
                gap,
                comment: true,
            });
            gap = false;
            continue;
        }

        let (last, next) = statement_end(lines, at, end, depth);

        units.push(Unit {
            start: first,
            head: at,
            end: last,
            gap,
            comment: false,
        });
        children(lines, at, last, depth, out);
        gap = false;
        at = next;
    }

    units
}

fn note_line(text: &str) -> bool {
    COMMENT.is_match(text) || ATTRIBUTE.is_match(text)
}

/// The last line of the statement that starts at HEAD, the line to go on from.
fn statement_end(lines: &[Line], head_at: usize, end: usize, depth: usize) -> (usize, usize) {
    let mut last = head_at;
    let mut at = head_at + 1;

    while at < end {
        let next = (at..end).find(|&i| !blank(&lines[i])).unwrap_or(end);

        // a blank line ends the statement unless deeper lines go on below it
        if next > at && !(next < end && indent(&lines[next]) > depth) {
            break;
        }

        at = next;

        if indent(&lines[at]) > depth || continues(head(&lines[at])) || OPEN_END.is_match(head(&lines[last])) {
            last = at;
            at += 1;
            continue;
        }

        break;
    }

    (last, at)
}

fn children(lines: &[Line], head_at: usize, last: usize, depth: usize, out: &mut Vec<Finding>) {
    let mut at = head_at + 1;

    while at <= last {
        if blank(&lines[at]) || indent(&lines[at]) <= depth {
            at += 1;
            continue;
        }

        let start = at;

        while at <= last && (blank(&lines[at]) || indent(&lines[at]) > depth) {
            at += 1;
        }

        check(lines, start, at, out);
    }
}

/// FUNCTION: a function body, the only body with a result to set apart (tidy rule 5).
fn judge(lines: &[Line], units: &[Unit], function: bool, out: &mut Vec<Finding>) {
    let code: Vec<&Unit> = units.iter().filter(|unit| !unit.comment).collect();
    let tails: Vec<&str> = code.iter().map(|unit| head(&lines[unit.end])).collect();
    let commas = tails.iter().filter(|tail| tail.ends_with(',')).count();
    let semis = tails.iter().filter(|tail| tail.ends_with(';')).count();

    // data (literals, fields) and match arms: 0 blank lines between their entries
    if (tails.len() > 1 && commas * 2 >= tails.len()) || code.iter().any(|unit| arm(head(&lines[unit.head]))) {
        return;
    }

    let setup = setup(lines, units);

    for (index, pair) in units.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        let last = index + 2 == units.len();

        let guard = setup[index + 1] && !is_decl(lines, after);

        if before.comment || !(lines[before.end].added || lines[after.start].added) {
            continue;
        }

        if after.gap && guard {
            out.push(Finding {
                line: after.start,
                rule: Rule::AboveGuard,
            });
        }

        if after.gap {
            continue;
        }

        let result = last && !after.comment && is_result(head(&lines[after.head]), after, semis * 2 >= tails.len() - 1);
        let sets_up = (setup[index], setup[index + 1]);

        if let Some(rule) = rule(lines, (before, after), sets_up, result, units.len(), function) {
            out.push(Finding {
                line: after.start,
                rule,
            });
        }
    }
}

fn is_result(text: &str, unit: &Unit, semicolons: bool) -> bool {
    RETURN.is_match(text) || (unit.end == unit.head && !text.ends_with([';', '{']) && semicolons)
}

/// Per unit: it sets up, as a declaration or a guard right under the line that sets its variable.
fn setup(lines: &[Line], units: &[Unit]) -> Vec<bool> {
    let mut setup: Vec<bool> = Vec::with_capacity(units.len());

    for (index, unit) in units.iter().enumerate() {
        let guard = index > 0 && setup[index - 1] && guards(lines, &units[index - 1], unit);

        setup.push(is_decl(lines, unit) || guard);
    }

    setup
}

/// GUARD is an early exit that stays under BEFORE: a 1-line guard too, or the declaration of a
/// variable it uses.
fn guards(lines: &[Line], before: &Unit, guard: &Unit) -> bool {
    let text = head(&lines[guard.head]);
    if guard.comment || guard.start != guard.head || !(GUARD.is_match(text) || exits(lines, guard)) {
        return false;
    }

    let declared = head(&lines[before.head]);
    if GUARD.is_match(declared) {
        return true;
    }

    let target = declared.split_once('=').map_or(declared, |(target, _)| target);

    let names: Vec<&str> = words(target).collect();
    let code = STRING.replace_all(text, "\"\"");

    words(&code).any(|word| names.contains(&word))
}

/// The names in TEXT. Shell reads `target` as `$target`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    WORD.find_iter(text).map(|word| word.as_str().trim_start_matches('$'))
}

/// UNIT is an `if` whose body only exits: `if (!rows) {` / `return;` / `}`, 0 `else`.
fn exits(lines: &[Line], unit: &Unit) -> bool {
    let depth = indent(&lines[unit.head]);
    let body = (unit.head + 1..=unit.end).find(|&i| !blank(&lines[i]));

    let closes_only = |i: usize| {
        let text = head(&lines[i]);

        CLOSE.is_match(text) && !CONT.is_match(text.trim_start_matches('}').trim_start())
    };

    IF.is_match(head(&lines[unit.head]))
        && body.is_some_and(|at| indent(&lines[at]) > depth && EXIT.is_match(head(&lines[at])))
        && (unit.head + 1..=unit.end)
            .filter(|&i| !blank(&lines[i]) && indent(&lines[i]) == depth)
            .all(closes_only)
}

fn rule(
    lines: &[Line],
    (before, after): (&Unit, &Unit),
    (before_sets_up, after_sets_up): (bool, bool),
    result: bool,
    count: usize,
    function: bool,
) -> Option<Rule> {
    let (before_head, after_head) = (head(&lines[before.head]), head(&lines[after.head]));
    let opens_with_note = after.start < after.head;

    // Go keeps `if err != nil` right under the line that sets err
    if GO_ERR.is_match(after_head) && before.end == before.head && ERR.is_match(before_head) {
        return None;
    }

    if is_block(lines, before) {
        Some(Rule::AfterBlock)
    } else if after_sets_up && !is_decl(lines, after) {
        // a guard right under its variable
        None
    } else if is_block(lines, after) {
        Some(if opens_with_note {
            Rule::AboveComment
        } else {
            Rule::BeforeBlock
        })
    } else if before_sets_up && !after_sets_up && !(result && count <= 5) {
        Some(if opens_with_note {
            Rule::AboveComment
        } else {
            Rule::AfterSetup
        })
    } else if function && result && count > 5 {
        Some(Rule::BeforeResult)
    } else {
        None
    }
}

/// UNIT declares, or assigns in a language of 0 `;`.
fn is_decl(lines: &[Line], unit: &Unit) -> bool {
    let text = head(&lines[unit.head]);
    let assigns = ASSIGN.is_match(text) && !head(&lines[unit.end]).ends_with(';');

    (DECL.is_match(text) || assigns) && !NOT_DECL.is_match(text)
}

fn is_block(lines: &[Line], unit: &Unit) -> bool {
    let text = head(&lines[unit.head]);

    unit.end != unit.head && !is_decl(lines, unit) && (KEYWORD.is_match(text) || BLOCK_END.is_match(text))
}

/// A match arm or switch case: `=>` outside brackets, or `case` / `default` / `when`.
fn arm(text: &str) -> bool {
    if ARM.is_match(text) {
        return true;
    }

    let mut depth = 0_i32;
    let bytes = text.as_bytes();

    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 && bytes.get(at + 1) == Some(&b'>') => return true,
            _ => {}
        }
    }

    false
}
