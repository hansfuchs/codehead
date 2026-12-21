//! The grammars of syntax colors (the code view) and of the comments check (the engine).

use std::sync::OnceLock;

use two_face::re_exports::syntect::parsing::SyntaxSet;

pub(crate) fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}
