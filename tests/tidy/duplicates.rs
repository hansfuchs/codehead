//! The same fn body twice in `src` (tests aside): 1 fn, called from both places. A copy drifts:
//! a fix reaches 1 of them (the output cap once lived in 3 harness drivers).

use std::collections::HashMap;

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::{Block, ImplItemFn, ItemFn};

use crate::{Finding, Source};

/// A body shorter than this (statements) is a call or a field: 2 of them are no copy.
const MIN_STATEMENTS: usize = 3;

/// A body seen first: in which source (its index), at which line, in which fn.
type Seen = HashMap<String, (usize, usize, String)>;

pub(crate) fn check(sources: &[Source]) -> Vec<Finding> {
    let mut seen = Seen::new();
    let mut findings = Vec::new();

    for (index, source) in sources.iter().enumerate().filter(|(_, source)| counted(source)) {
        let Ok(file) = syn::parse_file(&source.text) else {
            continue;
        };

        let mut bodies = Bodies::default();

        bodies.visit_file(&file);

        for (line, name, body) in bodies.found {
            findings.extend(compare(sources, index, (line, name, body), &mut seen));
        }
    }

    findings
}

/// The body of fn NAME at LINE of source INDEX against the ones SEEN: a finding when one has it.
fn compare(
    sources: &[Source],
    index: usize,
    (line, name, body): (usize, String, String),
    seen: &mut Seen,
) -> Option<Finding> {
    let Some((first, first_line, first_name)) = seen.get(&body) else {
        seen.insert(body, (index, line, name));
        return None;
    };

    let message = format!(
        "fn `{name}` has the body of `{first_name}` ({}:{first_line}): 1 fn for both",
        sources[*first].path.display()
    );

    Some(sources[index].finding(line, message))
}

/// Code of `src`, its test files aside (a test repeats its setup on purpose).
fn counted(source: &Source) -> bool {
    source.path.starts_with("src")
        && !source
            .path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with("_tests.rs"))
}

#[derive(Default)]
struct Bodies {
    found: Vec<(usize, String, String)>,
}

impl Bodies {
    fn note(&mut self, name: String, block: &Block) {
        if block.stmts.len() >= MIN_STATEMENTS {
            self.found
                .push((block.span().start().line, name, block.to_token_stream().to_string()));
        }
    }
}

impl<'ast> Visit<'ast> for Bodies {
    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        self.note(item.sig.ident.to_string(), &item.block);
        syn::visit::visit_item_fn(self, item);
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        self.note(item.sig.ident.to_string(), &item.block);
        syn::visit::visit_impl_item_fn(self, item);
    }
}

/// `cfg!(test)` in code of `src` (tests aside) at most this often: a test switch in the code is a
/// path the tests never take. Lower it when one goes; never raise it.
const MAX_TEST_SWITCHES: usize = 82;

/// The test switches of SOURCES over `MAX_TEST_SWITCHES`: 1 finding at the last one.
pub(crate) fn test_switches(sources: &[Source]) -> Vec<Finding> {
    let found: Vec<(&Source, usize)> = sources
        .iter()
        .filter(|source| counted(source))
        .flat_map(|source| {
            source
                .lines()
                .into_iter()
                .zip(1..)
                .filter(|(line, _)| line.contains("cfg!(test)") && !line.trim_start().starts_with("//"))
                .map(move |(_, number)| (source, number))
                .collect::<Vec<_>>()
        })
        .collect();

    if found.len() <= MAX_TEST_SWITCHES {
        return Vec::new();
    }

    let (source, line) = found[found.len() - 1];
    let message = format!(
        "{} `cfg!(test)` in code, max. {MAX_TEST_SWITCHES}: give the code a seam (a parameter, a trait) instead",
        found.len()
    );

    vec![source.finding(line, message)]
}
