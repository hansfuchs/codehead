//! Long comments check (setting `comments`): an agent's comment is 1 prose line inside the repo's width.

use std::path::Path;

use two_face::re_exports::syntect::parsing::SyntaxReference;

mod classify;
mod cli;
mod rules;
mod turn;

pub(crate) use cli::main;
pub(crate) use rules::Finding;
pub(crate) use turn::{Memory, Turn, after_turn};

/// What codehead does with an agent's long comments (setting `comments`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    /// Tells the agent at its next message, once per comment.
    #[default]
    Note,
}

impl Mode {
    pub(crate) fn parse(text: &str) -> Option<Mode> {
        match text.trim() {
            "off" => Some(Mode::Off),
            "note" => Some(Mode::Note),
            _ => None,
        }
    }
}

/// What an edit did to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Kept,
    Added,
    /// Rewritten in place: a line of the comment that was there.
    Changed,
}

/// Width when the repo sets none.
const WIDTH: usize = 100;
/// Bigger files: 0 check (data, bundles).
const MAX_BYTES: usize = 2 << 20;
/// Comment markers a line can start with (after its indent).
const MARKERS: [&str; 14] = [
    "//", "#", "--", ";", "%", "*", "/*", "<!--", "\"\"\"", "'''", "=begin", "{-", "(*", "///",
];

/// What the repo at ROOT says of comments: its width, the languages a linter demands docs in.
#[derive(Clone, Debug)]
pub(crate) struct Repo {
    /// None: 0 config sets one.
    width: Option<usize>,
    tab: usize,
    docs_demanded: Vec<&'static str>,
}

impl Repo {
    pub(crate) fn read(root: &Path) -> Repo {
        let text = |name: &str| crate::infra::agent_files::read_text(root, name).unwrap_or_default();
        let number = |name: &str, key: &str| setting(&text(name), key);
        let near = |name: &str, anchor: &str| number_near(&text(name), anchor);

        let prettier = [
            ".prettierrc",
            ".prettierrc.json",
            ".prettierrc.yaml",
            ".prettierrc.yml",
            ".prettierrc.toml",
            "package.json",
        ]
        .map(|name| number(name, "printWidth"));
        let eslint = ESLINT.map(|name| eslint_width(&text(name)));

        // shortcut: 1 width per repo, the widest, so a comment fits every config; per file when repos mix widths
        let width = [
            number(".editorconfig", "max_line_length"),
            number("rustfmt.toml", "max_width"),
            number(".rustfmt.toml", "max_width"),
            number("pyproject.toml", "line-length"),
            number("ruff.toml", "line-length"),
            number(".ruff.toml", "line-length"),
            number(".clang-format", "ColumnLimit"),
            number(".golangci.yml", "line-length"),
            number(".golangci.yaml", "line-length"),
            near(".rubocop.yml", "Layout/LineLength"),
            near("checkstyle.xml", "LineLength"),
            near("config/checkstyle/checkstyle.xml", "LineLength"),
        ]
        .into_iter()
        .chain(prettier)
        .chain(eslint)
        .flatten()
        // 0 is "no limit" (clang-format), small numbers are severities
        .filter(|width| *width >= 40)
        .max();
        let tab = number(".editorconfig", "tab_width")
            .or_else(|| number(".editorconfig", "indent_size"))
            .unwrap_or(4);

        Repo {
            width,
            tab,
            docs_demanded: docs_demanded(root, &text),
        }
    }

    /// The limits for a file with EXTENSION.
    fn limits(&self, extension: &str) -> rules::Limits {
        // gofmt sets 0 width: a Go comment gets none unless the repo sets one
        let default = if extension == "go" { usize::MAX } else { WIDTH };

        rules::Limits {
            width: self.width.unwrap_or(default),
            tab: self.tab,
            docs_demanded: self.docs_demanded.contains(&extension),
            data: DATA.contains(&extension),
        }
    }
}

/// `ESLint` configs.
const ESLINT: [&str; 8] = [
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.ts",
    ".eslintrc",
    ".eslintrc.json",
    ".eslintrc.js",
    ".eslintrc.cjs",
    "package.json",
];

/// Config languages: a commented-out setting there is code.
const DATA: [&str; 9] = [
    "toml",
    "yaml",
    "yml",
    "ini",
    "cfg",
    "conf",
    "properties",
    "env",
    "editorconfig",
];

/// The largest number after KEY (`key = 80`, `"key": 80`) in TEXT: every section counts.
fn setting(text: &str, key: &str) -> Option<usize> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().trim_start_matches('"').strip_prefix(key)?;
            let value = rest.trim_start_matches(['"', ' ', '\t', '=', ':']);

            value
                .split(|symbol: char| !symbol.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .max()
}

/// The `max-len` width of an `ESLint` config TEXT: 0 when off or comments are ignored, 80 when it names none.
fn eslint_width(text: &str) -> Option<usize> {
    let rest = &text[text.find("max-len")? + "max-len".len()..];
    let value = rest.trim_start_matches(['"', '\'', ':', ' ', '\t']);
    let rule = &value[..value.find(']')?];
    let level = rule.trim_start_matches(['[', ' ', '\n', '\t', '"', '\'']);
    if level.starts_with("off")
        || level.starts_with('0')
        || rule.contains("ignoreComments: true")
        || rule.contains("\"ignoreComments\": true")
    {
        return None;
    }

    Some(number_near(rule, "").unwrap_or(80))
}

/// The first number of 40+ within 200 bytes after ANCHOR in TEXT (`Max: 120`, `["error", 120]`).
fn number_near(text: &str, anchor: &str) -> Option<usize> {
    let rest = &text[text.find(anchor)? + anchor.len()..];
    let end = rest.char_indices().nth(200).map_or(rest.len(), |(byte, _)| byte);

    rest[..end]
        .split(|symbol: char| !symbol.is_ascii_digit())
        .filter_map(|digits| digits.parse().ok())
        .find(|number| *number >= 40)
}

/// File extensions whose doc comments a linter of the repo at ROOT demands: 0 judged.
fn docs_demanded(root: &Path, text: &dyn Fn(&str) -> String) -> Vec<&'static str> {
    let lines = |names: &[&str], wanted: &dyn Fn(&str) -> bool| names.iter().any(|name| text(name).lines().any(wanted));

    let mut demanded = Vec::new();

    let rust_on = |line: &str| {
        line.contains("missing_docs") && ["warn", "deny", "forbid"].iter().any(|level| line.contains(level))
    };

    if lines(&["Cargo.toml", "clippy.toml", "src/lib.rs", "src/main.rs"], &rust_on) {
        demanded.push("rs");
    }

    let python = [
        "pyproject.toml",
        "ruff.toml",
        ".ruff.toml",
        "setup.cfg",
        ".flake8",
        "tox.ini",
    ];

    if python.iter().any(|name| pydocstyle_on(&text(name))) {
        demanded.extend(["py", "pyi"]);
    }

    let jsdoc_on = |line: &str| {
        (line.contains("jsdoc/require-") && !line.contains("off") && !line.contains(": 0") && !line.contains(", 0"))
            || line.contains("jsdoc/recommended")
            || line.contains("jsdoc.configs")
    };

    if lines(&ESLINT, &jsdoc_on) {
        demanded.extend(["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]);
    }

    let exported = |line: &str| {
        let rule = line.trim().trim_start_matches("- ").trim_start_matches("name:").trim();

        rule.trim_matches(['"', '\'']) == "exported" || line.contains("[rule.exported]")
    };

    if lines(&[".golangci.yml", ".golangci.yaml", "revive.toml"], &exported) {
        demanded.push("go");
    }

    if csharp_docs_on(root, text) {
        demanded.push("cs");
    }

    demanded
}

/// A Python linter config TEXT turns pydocstyle (Ruff or flake8 `D` rules) on.
fn pydocstyle_on(text: &str) -> bool {
    if text.contains("[tool.pydocstyle]") || text.contains("[pydocstyle]") {
        return true;
    }

    let mut rest = text;

    // a `select` list, 1 line or many, up to its `]`
    while let Some(at) = rest.find("select") {
        let after = &rest[at + "select".len()..];
        let end = after.find(']').or_else(|| after.find('\n')).unwrap_or(after.len());
        if after[..end]
            .split(|symbol: char| !symbol.is_ascii_alphanumeric())
            .any(|token| {
                token == "ALL" || (token.starts_with('D') && token[1..].bytes().all(|byte| byte.is_ascii_digit()))
            })
        {
            return true;
        }

        rest = &after[end..];
    }

    false
}

/// The C# build at ROOT writes the XML docs and keeps CS1591 (a public member without docs) on.
fn csharp_docs_on(root: &Path, text: &dyn Fn(&str) -> String) -> bool {
    let projects = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;

            name.ends_with(".csproj").then_some(name)
        });

    let texts: Vec<String> = projects
        .chain(["Directory.Build.props".to_string()])
        .map(|name| text(&name))
        .collect();

    texts.iter().any(|text| text.contains("GenerateDocumentationFile>true"))
        && !texts
            .iter()
            .flat_map(|text| text.lines())
            .any(|line| line.contains("NoWarn") && line.contains("1591"))
}

/// The grammar of PATH (TEXT tells apart 2 languages of 1 extension). None: 0 grammar fits.
fn grammar(path: &str, text: &str) -> Option<&'static SyntaxReference> {
    let set = crate::infra::syntax::syntaxes();
    let file = Path::new(path);
    let name = file.file_name()?.to_str()?;
    let extension = file
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or(name);

    let shared = |names: &[&'static str]| {
        let language = hyperpolyglot::detectors::classify(text, names);

        set.find_syntax_by_name(match language {
            "Objective-C" => "Objective-C",
            "Prolog" => "Prolog",
            "Perl" => "Perl",
            _ => "MATLAB",
        })
    };

    // languages with 0 grammar that share one's comment syntax
    let alias = match (extension, name) {
        (_, "justfile" | "Justfile" | ".justfile") => "Makefile",
        (_, "BUILD" | "BUILD.bazel" | "WORKSPACE" | "WORKSPACE.bazel") | ("star" | "bzl", _) => "py",
        ("ino" | "pde", _) => "cpp",
        ("hlsl" | "hlsli" | "shader" | "cginc", _) => "glsl",
        ("prisma" | "thrift" | "fbs" | "cue", _) => "proto",
        ("hbs" | "handlebars" | "ejs" | "liquid" | "njk", _) => "html",
        _ => extension,
    };

    match alias {
        // `.fs` is GLSL's extension too
        "fs" | "fsi" | "fsx" => set.find_syntax_by_name("F#"),
        "m" => shared(&["MATLAB", "Objective-C"]),
        "pl" => shared(&["Perl", "Prolog"]),
        _ => set
            .find_syntax_by_extension(alias)
            .or_else(|| set.find_syntax_by_extension(name))
            .or_else(|| set.find_syntax_by_first_line(text.lines().next()?)),
    }
}

/// Files the check never reads: prose, data, lock files, minified code.
fn skipped(path: &str) -> bool {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");

    path.contains(".min.")
        || path.ends_with("-lock.json")
        || matches!(
            extension.to_ascii_lowercase().as_str(),
            "lock"
                | "md"
                | "mdx"
                | "markdown"
                | "rst"
                | "txt"
                | "adoc"
                | "org"
                | "json"
                | "jsonc"
                | "csv"
                | "tsv"
                | "svg"
                | "ipynb"
                | "snap"
        )
}

/// The last added line of LINES that can be in a long comment. None: the file needs 0 parse.
fn candidate(lines: &[&str], added: &dyn Fn(usize) -> bool, limits: &rules::Limits) -> Option<usize> {
    let marked = |i: usize| {
        lines
            .get(i)
            .is_some_and(|line| MARKERS.iter().any(|marker| line.trim_start().starts_with(marker)))
    };

    (0..lines.len()).rev().find(|&i| {
        added(i)
            && ((i > 0 && added(i - 1))
                || added(i + 1)
                || (i > 0 && marked(i - 1))
                || marked(i + 1)
                || rules::width(lines[i], limits.tab) > limits.width)
    })
}

/// Why a file got 0 findings without a judgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unjudged {
    /// 0 grammar for its language.
    Language,
    /// Past the lines a turn may parse.
    Budget,
}

/// Long comments of PATH (TEXT) on lines EDIT added (0-based); BUDGET: lines left to parse.
pub(crate) fn scan(
    path: &str,
    text: &str,
    edit: &dyn Fn(usize) -> Edit,
    repo: &Repo,
    budget: &mut usize,
) -> Result<Vec<Finding>, Unjudged> {
    if skipped(path) || text.len() > MAX_BYTES || crate::engine::density::generated(text) {
        return Ok(Vec::new());
    }

    let texts: Vec<&str> = text.split('\n').map(|line| line.trim_end_matches('\r')).collect();
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    let limits = repo.limits(extension);
    let added = |i: usize| edit(i) != Edit::Kept;
    let Some(last) = candidate(&texts, &added, &limits) else {
        return Ok(Vec::new());
    };

    let syntax = grammar(path, text).ok_or(Unjudged::Language)?;
    let flags = crate::engine::density::syntax(path);
    let from = parse_start(&texts, &added, last, *budget, flags)?;
    let classes = classify::classes(syntax, text, from, last).ok_or(Unjudged::Language)?;

    *budget = budget.saturating_sub(classes.len() - from);

    let in_string = flags.map_or_else(Vec::new, |flags| crate::engine::density::mask::in_string(&texts, flags));
    let lines: Vec<rules::Line> = classes
        .iter()
        .zip(&texts)
        .enumerate()
        .map(|(i, (&class, text))| rules::Line {
            text,
            // a docstring is a string to the lexer and a doc to the grammar; else the lexer knows
            class: if in_string.get(i) == Some(&true) && !matches!(class, classify::Class::Comment { doc: true, .. }) {
                classify::Class::Code
            } else {
                class
            },
            added: added(i),
            changed: edit(i) == Edit::Changed,
        })
        .collect();

    Ok(rules::findings(&lines, &limits))
}

/// Where to parse from so lines through LAST fit BUDGET: 0, or top-level code above the first added line.
fn parse_start(
    texts: &[&str],
    added: &dyn Fn(usize) -> bool,
    last: usize,
    budget: usize,
    flags: Option<u16>,
) -> Result<usize, Unjudged> {
    if last < budget {
        return Ok(0);
    }

    let flags = flags.ok_or(Unjudged::Budget)?;
    let first = (0..=last).find(|&i| added(i)).unwrap_or(last);
    let masked = crate::engine::density::mask::masked(texts, flags);

    let top_level = |i: &usize| {
        let line = texts[*i];

        !masked[*i]
            && line.starts_with(|symbol: char| !symbol.is_whitespace())
            && !MARKERS.iter().any(|marker| line.starts_with(marker))
    };

    let from = (0..first).rev().find(top_level).unwrap_or(0);
    if last - from >= budget {
        return Err(Unjudged::Budget);
    }

    Ok(from)
}

#[cfg(test)]
#[path = "comments_tests.rs"]
mod tests;
