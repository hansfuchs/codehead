//! Per line of a file: blank, code, comment, or code with a trailing comment, by its grammar.

use std::sync::LazyLock;

use two_face::re_exports::syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference};
use two_face::re_exports::syntect::util::LinesWithEndings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Blank,
    Code,
    /// Comment text only. DOC: a doc or docstring; INSIDE: it goes on a block from above.
    Comment {
        doc: bool,
        inside: bool,
    },
    /// Code, then a comment from char column AT.
    Trailing {
        at: usize,
    },
}

struct Scopes {
    comment: Scope,
    docs: [Scope; 4],
}

static SCOPES: LazyLock<Scopes> = LazyLock::new(|| Scopes {
    comment: scope("comment"),
    docs: [
        scope("comment.block.documentation"),
        scope("comment.line.documentation"),
        // Elixir's @doc and @moduledoc
        scope("comment.documentation"),
        scope("string.quoted.docstring"),
    ],
});

fn scope(name: &str) -> Scope {
    Scope::new(name).expect("a valid scope name")
}

/// (comment, doc) for the innermost scopes of STACK.
fn kind(stack: &ScopeStack) -> (bool, bool) {
    let scopes = &*SCOPES;
    let doc = stack
        .as_slice()
        .iter()
        .any(|held| scopes.docs.iter().any(|doc| doc.is_prefix_of(*held)));
    let comment = doc || stack.as_slice().iter().any(|held| scopes.comment.is_prefix_of(*held));

    (comment, doc)
}

/// Each line's class in TEXT from line FROM (above: code) through UNTIL's comment. None: a grammar error.
pub(super) fn classes(syntax: &SyntaxReference, text: &str, from: usize, until: usize) -> Option<Vec<Class>> {
    let set = crate::infra::syntax::syntaxes();
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut out = vec![Class::Code; from];

    for line in LinesWithEndings::from(text).skip(from) {
        let ops = state.parse_line(line, set).ok()?;
        let mut chars = Chars::default();
        let mut at = 0;

        let (inside, doc) = kind(&stack);

        chars.inside = inside;
        chars.doc = doc;

        for (position, op) in ops {
            chars.take(&line[at..position], kind(&stack));
            stack.apply(&op).ok()?;
            at = position;
        }

        chars.take(&line[at..], kind(&stack));

        // a blank line in a block that goes on (a docstring's paragraphs) is part of it
        let class = match chars.class() {
            Class::Blank if inside && kind(&stack).0 => Class::Comment { doc, inside },
            class => class,
        };

        let done = out.len() >= until && !matches!(class, Class::Comment { .. } | Class::Blank);

        out.push(class);

        if done {
            break;
        }
    }

    Some(out)
}

/// What the visible chars of 1 line are.
#[derive(Default)]
struct Chars {
    column: usize,
    code: bool,
    comment: Option<usize>,
    doc: bool,
    inside: bool,
    /// The first visible char is a comment's.
    comment_first: Option<bool>,
}

impl Chars {
    fn take(&mut self, chunk: &str, (comment, doc): (bool, bool)) {
        let start = self.column;

        self.column += chunk.chars().count();

        let Some(first) = chunk.chars().position(|symbol| !symbol.is_whitespace()) else {
            return;
        };

        self.comment_first.get_or_insert(comment);

        if comment {
            self.comment.get_or_insert(start + first);
            self.doc |= doc;
        } else {
            self.code = true;
        }
    }

    fn class(&self) -> Class {
        match (self.comment_first, self.comment) {
            (None, _) => Class::Blank,
            (Some(true), _) if !self.code => Class::Comment {
                doc: self.doc,
                inside: self.inside,
            },
            (Some(false), Some(at)) => Class::Trailing { at },
            _ => Class::Code,
        }
    }
}
