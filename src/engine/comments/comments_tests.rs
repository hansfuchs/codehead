use std::path::Path;

use super::*;

fn repo() -> Repo {
    Repo {
        width: None,
        tab: 4,
        docs_demanded: Vec::new(),
    }
}

/// `line:size` per long comment of TEXT in PATH, every line added.
fn long(path: &str, text: &str) -> Vec<String> {
    long_in(path, text, &|_| Edit::Added, &repo())
}

fn long_in(path: &str, text: &str, edit: &dyn Fn(usize) -> Edit, repo: &Repo) -> Vec<String> {
    let mut budget = usize::MAX;
    let found = scan(path, text, edit, repo, &mut budget).expect("a known language");

    found
        .iter()
        .map(|finding| format!("{}:{}", finding.line + 1, finding.size()))
        .collect()
}

/// The long comments per sample in `fixtures/<name>.txt`: `.txt` keeps tidy and the toolchains off them.
const SAMPLES: &[(&str, &[&str])] = &[
    ("Dockerfile", &["1:2 lines"]),
    ("Makefile", &["1:2 lines"]),
    ("a.c", &["1:2 lines", "3:2 lines"]),
    ("a.clj", &["1:2 lines"]),
    ("a.cmake", &["1:2 lines"]),
    ("a.cs", &[]),
    ("a.css", &["1:2 lines"]),
    ("a.dart", &["1:2 lines"]),
    ("a.erl", &["1:2 lines"]),
    ("a.ex", &["3:2 lines", "6:2 lines"]),
    ("a.go", &["2:2 lines"]),
    ("a.gradle", &["1:2 lines"]),
    ("a.graphql", &["1:2 lines"]),
    ("a.hs", &["1:2 lines", "3:2 lines"]),
    ("a.html", &["1:2 lines", "4:2 lines", "8:2 lines"]),
    ("a.ini", &["1:2 lines"]),
    ("a.java", &["2:2 lines"]),
    ("a.jl", &["1:2 lines"]),
    ("a.kt", &["1:2 lines"]),
    ("a.lua", &["1:2 lines", "3:2 lines"]),
    ("a.m", &["1:2 lines"]),
    ("a.matlab", &["1:2 lines"]),
    ("a.ml", &["1:2 lines"]),
    ("a.nix", &["1:2 lines"]),
    ("a.php", &["2:2 lines", "4:2 lines"]),
    ("a.pl", &["1:2 lines"]),
    ("a.proto", &["1:2 lines"]),
    ("a.py", &["2:2 lines", "9:2 lines"]),
    ("a.r", &["1:2 lines"]),
    ("a.rb", &["4:2 lines"]),
    ("a.rs", &["1:2 lines", "4:2 lines", "10:2 lines"]),
    ("a.scala", &["1:2 lines"]),
    ("a.scss", &["1:2 lines"]),
    ("a.sh", &["2:2 lines"]),
    ("a.sql", &["1:2 lines", "3:2 lines"]),
    ("a.svelte", &["2:2 lines", "5:2 lines"]),
    ("a.swift", &["1:2 lines"]),
    ("a.tf", &["1:4 lines"]),
    ("a.toml", &["1:2 lines"]),
    ("a.ts", &["7:2 lines"]),
    ("a.vue", &["2:2 lines", "6:2 lines"]),
    ("a.yaml", &["1:2 lines"]),
    ("a.zig", &["1:2 lines"]),
];

#[test]
fn every_language_sample_gets_its_long_comments_only() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(file!())
        .with_file_name("fixtures");

    for (name, want) in SAMPLES {
        let text = std::fs::read_to_string(dir.join(format!("{name}.txt"))).unwrap();

        assert_eq!(long(name, &text), *want, "{name}");
    }

    for name in ["a.astro", "a.vb", "a.vbs"] {
        let text = std::fs::read_to_string(dir.join(format!("{name}.txt"))).unwrap();
        let mut budget = usize::MAX;

        assert_eq!(
            scan(name, &text, &|_| Edit::Added, &repo(), &mut budget),
            Err(Unjudged::Language),
            "{name}"
        );
    }
}

#[test]
fn one_line_comments_and_tool_lines_pass() {
    let tools = "// eslint-disable-next-line no-console\n// logs the id for the support desk\nconsole.log(id);\n";
    let tags =
        "/**\n * Adds 2 numbers.\n * @param a the first\n * @returns the sum\n */\nexport function add(a, b) {}\n";
    let license = "// SPDX-License-Identifier: MIT\n// Copyright 2026 Example\nfn main() {}\n";
    let sections = "/// Opens the file.\n///\n/// # Errors\n///\n/// When it is missing.\nfn open() {}\n";
    let google = "def add(a):\n    \"\"\"Adds 1.\n\n    Args:\n        a: the number.\n    \"\"\"\n";
    let sphinx = "def add(a):\n    \"\"\"Adds 1.\n\n    :param a: the number.\n    :returns: a + 1.\n    \"\"\"\n";
    let fenced = "/// Adds 2 numbers.\n///\n/// ```\n/// let x = add(1, 2);\n/// ```\nfn add() {}\n";

    assert_eq!(long("a.rs", "// the why\nfn main() {}\n"), Vec::<String>::new());
    assert_eq!(long("a.ts", tools), Vec::<String>::new());
    assert_eq!(long("a.js", tags), Vec::<String>::new());
    assert_eq!(long("a.rs", license), Vec::<String>::new());
    assert_eq!(long("a.rs", fenced), Vec::<String>::new());
    assert_eq!(long("a.rs", sections), Vec::<String>::new());
    assert_eq!(long("a.py", google), Vec::<String>::new());
    assert_eq!(long("a.py", sphinx), Vec::<String>::new());
    assert_eq!(
        long("a.cs", "#region Setup\n// why it waits\n#endregion\n"),
        Vec::<String>::new()
    );
}

#[test]
fn a_comment_split_by_a_blank_line_is_still_1_comment() {
    let text = "fn main() {\n    // first half\n\n    // second half\n    go();\n}\n";

    assert_eq!(long("a.rs", text), ["2:2 lines"]);
}

#[test]
fn a_file_header_and_the_doc_under_it_are_2_comments() {
    assert_eq!(
        long("a.rs", "//! The cache.\n\n/// Its size.\nconst A: u8 = 1;\n"),
        [""; 0]
    );
    assert_eq!(
        long(
            "a.rs",
            "//! The cache.\n\n/// Its size,\n/// in MB.\nconst A: u8 = 1;\n"
        ),
        ["3:2 lines"]
    );
}

#[test]
fn a_line_added_to_an_old_comment_counts_but_not_to_a_long_old_one() {
    let text = "// old line\n// new line\nfn main() {}\n";
    let old_long = "// old 1\n// old 2\n// new\nfn main() {}\n";

    assert_eq!(
        long_in(
            "a.rs",
            text,
            &|i| if i == 1 { Edit::Added } else { Edit::Kept },
            &repo()
        ),
        ["2:2 lines"]
    );
    assert_eq!(
        long_in(
            "a.rs",
            old_long,
            &|i| if i == 2 { Edit::Added } else { Edit::Kept },
            &repo()
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_wide_comment_counts_but_not_a_long_url() {
    let wide = format!("// {}\nfn main() {{}}\n", "word ".repeat(25));
    let url = format!("// see https://example.com/{}\nfn main() {{}}\n", "a".repeat(120));
    let last_word = format!("// {}longer\nfn main() {{}}\n", "word ".repeat(19));

    assert_eq!(long("a.rs", &wide), ["1:128 wide"]);
    assert_eq!(long("a.rs", &last_word), ["1:104 wide"]);
    assert_eq!(long("a.rs", &url), Vec::<String>::new());
}

#[test]
fn trailing_comments_join_the_comment_lines_under_them() {
    let text = "let x = 1; // first\n           // second\nlet y = 2; // own\nlet z = 3; // own\n";

    assert_eq!(long("a.rs", text), ["1:2 lines"]);
}

#[test]
fn docs_a_linter_demands_pass() {
    let text = "/// Adds.\n/// Twice.\npub fn add() {}\n";
    let demanding = Repo {
        docs_demanded: vec!["rs"],
        ..repo()
    };

    assert_eq!(
        long_in("a.rs", text, &|_| Edit::Added, &demanding),
        Vec::<String>::new()
    );
    assert_eq!(long("a.rs", text), ["1:2 lines"]);
}

#[test]
fn a_script_gets_its_grammar_from_its_shebang() {
    assert_eq!(
        long("tool", "#!/usr/bin/env python3\n# one\n# two\nprint(1)\n"),
        ["2:2 lines"]
    );
}

#[test]
fn generated_files_and_data_are_skipped_and_the_budget_ends_a_turn() {
    let comment = "// one\n// two\nfn main() {}\n";
    let mut budget = 1;

    assert_eq!(long("notes.md", "one\ntwo\n"), Vec::<String>::new());
    assert_eq!(long("a.rs", &format!("// @generated\n{comment}")), Vec::<String>::new());
    assert_eq!(
        scan("a.rs", comment, &|_| Edit::Added, &repo(), &mut budget),
        Err(Unjudged::Budget)
    );
}

#[test]
fn the_repo_sets_the_width() {
    let dir = std::env::temp_dir().join(format!("codehead-comments-repo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".editorconfig"), "[*]\nmax_line_length = 80\ntab_width = 2\n").unwrap();
    std::fs::write(dir.join("rustfmt.toml"), "max_width = 120\n").unwrap();

    let read = Repo::read(&dir);

    assert_eq!((read.width, read.tab), (Some(120), 2));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn doc_fields_of_every_convention_pass() {
    let csharp = "/// <summary>\n/// Loads the rows.\n/// </summary>\n/// <param name=\"path\">The path.</param>\n/// <returns>The rows.</returns>\npublic Rows Load(string path) {}\n";
    let csharp_remarks =
        "/// <summary>Loads.</summary>\n/// <remarks>\n/// Long remarks.\n/// More.\n/// </remarks>\nvoid Load() {}\n";
    let go = "// Load reads the file.\n//\n// Deprecated: use Open.\nfunc Load() {}\n";
    let yard = "# Reads the file.\n# @param path [String] the file to read\n# @return [String] its text\ndef read(path); end\n";
    let swift = "/// Reads the file.\n/// - Parameter path: the file.\n/// - Returns: its text.\nfunc read(path: String) -> String {}\n";
    let swift_list = "/// Reads.\n/// - Parameters:\n///   - path: the file.\n///   - mode: how.\nfunc read() {}\n";
    let doxygen =
        "/**\n * \\brief Loads the rows.\n * \\param path the file\n * \\return the rows\n */\nint load(char *path);\n";
    let jsdoc = "/**\n * Loads rows.\n * @param path the file to read, relative to the\n *   repo root\n */\nfunction load(path) {}\n";
    let rest =
        "def f():\n    \"\"\"Adds 1.\n\n    .. deprecated:: 2.0\n       Use g instead, it is faster.\n    \"\"\"\n";
    let pod = "=head1 NAME\n\nFoo - does bar\n\n=head1 SYNOPSIS\n\n  use Foo;\n\n=cut\nmy $x = 1;\n";

    for (path, text) in [
        ("a.cs", csharp),
        ("a.cs", csharp_remarks),
        ("a.go", go),
        ("a.rb", yard),
        ("a.swift", swift),
        ("a.swift", swift_list),
        ("a.c", doxygen),
        ("a.ts", jsdoc),
        ("a.py", rest),
        ("a.pl", pod),
    ] {
        assert_eq!(long(path, text), Vec::<String>::new(), "{path}: {text}");
    }
}

#[test]
fn a_heading_or_section_holds_its_fields_only() {
    let free = "/// Loads.\n///\n/// # Notes\n/// It caches.\n/// It retries.\nfn load() {}\n";
    let after = "/// Loads.\n///\n/// # Errors\n///\n/// When it is missing.\n///\n/// It caches.\nfn load() {}\n";

    assert_eq!(long("a.rs", free), ["1:4 lines"]);
    assert_eq!(long("a.rs", after), ["1:2 lines"]);
}

#[test]
fn config_settings_fences_and_tasks_are_no_long_prose() {
    let toml = "[server]\n# the bind address\n# host = \"0.0.0.0\"\n# workers = 4\nport = 80\n";
    let fence = format!(
        "/// Adds.\n///\n/// ```\n/// let x = {};\n/// ```\nfn add() {{}}\n",
        "1 + ".repeat(30)
    );
    let tasks = "fn main() {\n    // TODO: drop the cache\n    // TODO: read lazily\n    go();\n}\n";

    assert_eq!(long("a.toml", toml), Vec::<String>::new());
    assert_eq!(long("a.rs", &fence), Vec::<String>::new());
    assert_eq!(long("a.rs", tasks), Vec::<String>::new());
}

#[test]
fn go_has_no_width_unless_the_repo_sets_one() {
    let wide = format!("// {}\nfunc main() {{}}\n", "word ".repeat(25));

    assert_eq!(long("a.go", &wide), Vec::<String>::new());
    assert_eq!(long("a.rs", &wide.replace("func", "fn")), ["1:128 wide"]);
}

#[test]
fn languages_without_a_grammar_borrow_one_with_their_comments() {
    for path in [
        "a.fs", "a.ino", "BUILD", "a.star", "justfile", "a.hlsl", "a.prisma", "a.hbs",
    ] {
        let mut budget = usize::MAX;

        let text = if path == "a.hbs" {
            "<!-- one\ntwo -->\n<p></p>\n"
        } else {
            "// one\n// two\nx\n"
        };

        let text = if ["BUILD", "a.star", "justfile"].contains(&path) {
            "# one\n# two\nx = 1\n"
        } else {
            text
        };

        assert!(
            scan(path, text, &|_| Edit::Added, &repo(), &mut budget).is_ok(),
            "{path}"
        );
    }
}

#[test]
fn a_comment_deep_in_a_big_file_is_judged_from_a_window() {
    let text = format!(
        "{}fn last() {{\n    // one\n    // two\n    go();\n}}\n",
        "fn a() {}\n".repeat(5000)
    );
    let mut budget = turn::BUDGET;
    let found = scan(
        "a.rs",
        &text,
        &|i| if i > 5000 { Edit::Added } else { Edit::Kept },
        &repo(),
        &mut budget,
    );

    assert_eq!(found.map(|found| found[0].line), Ok(5001));
}

#[test]
fn the_repo_width_comes_from_every_linter_config() {
    let dir = std::env::temp_dir().join(format!("codehead-comments-linters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".clang-format"), "ColumnLimit: 0\n").unwrap();
    std::fs::write(dir.join(".eslintrc.json"), "{ \"rules\": { \"max-len\": [2, 110] } }\n").unwrap();

    assert_eq!(Repo::read(&dir).width, Some(110));

    std::fs::write(dir.join(".rubocop.yml"), "Layout/LineLength:\n  Max: 130\n").unwrap();

    assert_eq!(Repo::read(&dir).width, Some(130));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn docs_count_as_demanded_only_when_the_rule_is_on() {
    let dir = std::env::temp_dir().join(format!("codehead-comments-demanded-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[lints.rust]\nmissing_docs = \"allow\"\n").unwrap();
    std::fs::write(dir.join("pyproject.toml"), "[tool.ruff.lint]\nignore = [\"D\"]\n").unwrap();

    assert_eq!(Repo::read(&dir).docs_demanded, Vec::<&str>::new());

    std::fs::write(dir.join("Cargo.toml"), "[lints.rust]\nmissing_docs = \"warn\"\n").unwrap();
    std::fs::write(
        dir.join("pyproject.toml"),
        "[tool.ruff.lint]\nselect = [\n  'E',\n  'D',\n]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("App.csproj"),
        "<GenerateDocumentationFile>true</GenerateDocumentationFile>\n",
    )
    .unwrap();

    assert_eq!(Repo::read(&dir).docs_demanded, ["rs", "py", "pyi", "cs"]);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unknown_tag_holds_0_prose_and_a_known_one_2_lines() {
    let note = "/// Loads rows.\n/// @note\n///   this is line one\n///   this is line two\nfn b() {}\n";
    let param = "/// Loads rows.\n/// @param x the rows\n///   which line one\n///   which line two\n///   which line three\n///   which line four\nfn b() {}\n";

    assert_eq!(long("a.rs", note), ["1:3 lines"]);
    assert_eq!(long("a.rs", param), ["1:3 lines"]);
}

#[test]
fn doc_lists_of_names_and_tables_are_no_prose() {
    let list = "/// Sums the values.\n///\n/// - `a`: the first\n/// - `b`: the second\nfn d() {}\n";
    let table = "// Sums.\n// | col a | col b |\n// | --- | --- |\n// | 1 | 2 |\nfn d() {}\n";

    assert_eq!(long("a.rs", list), Vec::<String>::new());
    assert_eq!(long("a.rs", table), Vec::<String>::new());
}

#[test]
fn a_commented_out_yaml_block_is_no_prose() {
    let text = "name: x\n# services:\n#   web:\n#     image: nginx:latest\n#     command: npm run start\n#     ports:\n#       - \"8080:80\"\n";

    assert_eq!(long("c.yaml", text), Vec::<String>::new());
}

#[test]
fn a_go_doc_above_a_declaration_passes_when_the_linter_demands_it() {
    let text = "package a\n\n// Load reads the file.\n// It caches rows for 5 minutes.\nfunc Load() {}\n";
    let demanded = Repo {
        docs_demanded: vec!["go"],
        ..repo()
    };

    assert_eq!(long("a.go", text), ["3:2 lines"]);
    assert_eq!(long_in("a.go", text, &|_| Edit::Added, &demanded), Vec::<String>::new());
}

#[test]
fn the_widest_section_wins_and_a_rule_that_is_off_sets_0_width() {
    let dir = std::env::temp_dir().join(format!("codehead-comments-sections-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(".editorconfig"),
        "[*.md]\nmax_line_length = 80\n\n[*.py]\nmax_line_length = 120\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".eslintrc.json"),
        "{ \"max-len\": \"off\", \"max-lines\": [\"error\", 300] }\n",
    )
    .unwrap();

    assert_eq!(Repo::read(&dir).width, Some(120));

    std::fs::write(dir.join(".golangci.yml"), "rules:\n  - name: unexported-return\n").unwrap();

    assert_eq!(Repo::read(&dir).docs_demanded, Vec::<&str>::new());

    std::fs::write(dir.join(".golangci.yml"), "rules:\n  - name: exported\n").unwrap();

    assert_eq!(Repo::read(&dir).docs_demanded, ["go"]);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn prose_in_pipes_counts_and_comments_eslint_ignores_have_0_width() {
    let text = "// | prose in pipes |\n// | more prose in pipes |\nfn d() {}\n";

    assert_eq!(long("a.rs", text), ["1:2 lines"]);
    assert_eq!(
        eslint_width("\"max-len\": [\"error\", { \"code\": 90, \"ignoreComments\": true }]"),
        None
    );
}
