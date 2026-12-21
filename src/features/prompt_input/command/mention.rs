use super::{Item, Kind, Pos, TextArea};

/// The text ITEM puts in place of `>query` at AT; a thread adds its id, so `thread_read` finds it in any repo.
pub(super) fn item_text(input: &TextArea, at: Pos, kind: Kind, item: &Item) -> String {
    let text = mention_text(input, at, kind, &item.insert);

    if kind == Kind::Threads && !item.id.is_empty() {
        format!("{text} (id {})", item.id)
    } else {
        text
    }
}

/// The word that names a mention of KIND in the text, and its plural. None: skills (`/name` goes in as is).
fn words(kind: Kind) -> Option<(&'static str, &'static str)> {
    match kind {
        Kind::Files => Some(("file", "files")),
        Kind::Notes => Some(("note", "notes")),
        Kind::Threads => Some(("thread", "threads")),
        Kind::Artifacts => Some(("artifact", "artifacts")),
        Kind::Branches => Some(("branch", "branches")),
        Kind::Issues => Some(("issue", "issues")),
        Kind::Skills => None,
    }
}

/// The text for `>query` at AT, as `branch "perf/test"`; a kind or quote typed before AT is not repeated.
pub(super) fn mention_text(input: &TextArea, at: Pos, kind: Kind, value: &str) -> String {
    let Some((word, plural)) = words(kind) else {
        return value.to_string();
    };

    let before = input.before(at);
    if before.ends_with('"') {
        return format!("{value}\"");
    }

    let head = before.trim_end().to_lowercase();

    let named = [word, plural].into_iter().any(|name| {
        head.strip_suffix(name)
            .is_some_and(|rest| rest.chars().last().is_none_or(|character| !character.is_alphanumeric()))
    });

    let space = if before.is_empty() || before.ends_with(char::is_whitespace) {
        ""
    } else {
        " "
    };

    if named {
        format!("{space}\"{value}\"")
    } else {
        format!("{space}{word} \"{value}\"")
    }
}
