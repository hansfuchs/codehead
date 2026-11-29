//! Imports between layers. engine, infra, domain: 0 UI. ui: 0 features. features: 0 code of
//! another feature, 0 screens. screens compose the features.

use crate::tree::{feature_of, parts};
use crate::{Finding, Source};

struct Rules {
    layer: String,
    forbidden: &'static [&'static str],
    own: Option<String>,
    depth: Option<usize>,
}

pub(crate) fn check(source: &Source) -> Vec<Finding> {
    let parts = parts(source);

    if parts.len() < 3 || parts[0] != "src" {
        return Vec::new();
    }

    let rules = Rules {
        layer: parts[1].clone(),
        forbidden: forbidden(&parts[1]),
        own: (parts[1] == "features").then(|| feature_of(source)).flatten(),
        depth: feature_depth(&parts),
    };

    let mut findings: Vec<Finding> = source
        .lines()
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().starts_with("//"))
        .flat_map(|(index, line)| {
            problems(&rules, line.trim())
                .into_iter()
                .map(move |message| (index, message))
        })
        .map(|(index, message)| source.finding(index + 1, message))
        .collect();

    // `use crate::{ui::theme, …}` (1 line or more): each name of the group as `crate::name`
    findings.extend(
        grouped(&source.text)
            .into_iter()
            .filter(|(_, head)| rules.forbidden.contains(&head.as_str()))
            .map(|(line, head)| source.finding(line, format!("`{}` must not import `crate::{head}`", rules.layer))),
    );

    findings
}

/// The 1st name of each item in the `crate::{…}` groups of TEXT, with its line (1-based).
fn grouped(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut group: Option<Group> = None;

    for (index, line) in text.lines().enumerate() {
        let rest = match (&group, line.find("crate::{")) {
            (Some(_), _) => line,
            (None, Some(at)) => &line[at + "crate::{".len()..],
            (None, None) => continue,
        };

        let open = group.get_or_insert_with(Group::default);

        if rest.chars().any(|letter| open.step(letter, index + 1, &mut found)) {
            group = None;
        }
    }

    found
}

/// 1 `crate::{…}` group being read: its brace depth, the item so far and its line.
#[derive(Default)]
struct Group {
    depth: usize,
    item: String,
    line: usize,
}

impl Group {
    /// LETTER of LINE; true: the group closed.
    fn step(&mut self, letter: char, line: usize, found: &mut Vec<(usize, String)>) -> bool {
        match (letter, self.depth) {
            ('{', _) => self.depth += 1,
            ('}', 0) => return self.take(found),
            ('}', _) => self.depth -= 1,
            (',', 0) => {
                self.take(found);
            }
            (_, 0) if letter.is_alphanumeric() || letter == '_' || letter == ':' => self.add(letter, line),
            _ => {}
        }

        false
    }

    fn add(&mut self, letter: char, line: usize) {
        if self.item.is_empty() {
            self.line = line;
        }

        self.item.push(letter);
    }

    /// The item's 1st name into FOUND; true (the caller's "closed" when at a `}`).
    fn take(&mut self, found: &mut Vec<(usize, String)>) -> bool {
        let head = self.item.split("::").next().unwrap_or_default();

        if !head.is_empty() {
            found.push((self.line, head.to_string()));
        }

        self.item.clear();
        true
    }
}

fn problems(rules: &Rules, code: &str) -> Vec<String> {
    let layer = &rules.layer;
    let mut problems: Vec<String> = rules
        .forbidden
        .iter()
        .filter(|forbidden| names(code, &format!("crate::{forbidden}")).next().is_some())
        .map(|forbidden| format!("`{layer}` must not import `crate::{forbidden}`"))
        .collect();

    if let Some(own) = &rules.own {
        let message = |other| format!("feature `{own}` imports feature `{other}`: move the shared code down a layer");

        problems.extend(other_features(code, own).map(message));
    }

    if rules
        .depth
        .is_some_and(|depth| code.contains(&"super::".repeat(depth + 1)))
    {
        problems.push("`super::` leaves the feature folder".to_string());
    }

    problems
}

fn forbidden(layer: &str) -> &'static [&'static str] {
    match layer {
        "engine" | "infra" | "domain" => &["ui", "features", "screens", "perf"],
        "ui" => &["features", "screens", "perf"],
        "features" => &["screens", "perf"],
        _ => &[],
    }
}

/// Module levels below the feature folder: `mod.rs` 0, `a.rs` 1, `a/b.rs` 2. None: not a feature.
fn feature_depth(parts: &[String]) -> Option<usize> {
    let rest = parts.get(3..).filter(|_| parts[1] == "features")?;
    let is_mod = rest.last().is_some_and(|name| name == "mod.rs");

    Some(rest.len() - usize::from(is_mod))
}

/// The identifiers right after each `prefix` in `code` that end at a word boundary.
fn names<'code>(code: &'code str, prefix: &str) -> impl Iterator<Item = &'code str> {
    code.match_indices(prefix).filter_map(move |(at, _)| {
        let before = code[..at].chars().next_back();
        let rest = &code[at + prefix.len()..];
        let boundary = rest
            .chars()
            .next()
            .is_none_or(|next| !next.is_alphanumeric() && next != '_');
        let starts_word = before.is_none_or(|prev| !prev.is_alphanumeric() && prev != '_');

        (boundary && starts_word).then_some(rest)
    })
}

fn other_features<'code>(code: &'code str, own: &str) -> impl Iterator<Item = &'code str> {
    let own = own.to_string();

    code.match_indices("features::").filter_map(move |(at, prefix)| {
        let rest = &code[at + prefix.len()..];
        let end = rest
            .find(|next: char| !next.is_alphanumeric() && next != '_')
            .unwrap_or(rest.len());
        let name = &rest[..end];

        (!name.is_empty() && name != own).then_some(name)
    })
}
