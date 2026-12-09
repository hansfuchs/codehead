use super::*;
use Rule::{AboveComment, AboveGuard, AfterBlock, AfterSetup, BeforeBlock, BeforeResult};
use rules::Rule;

/// The findings in LINES of a file named PATH, 1-based. A line that starts with `~` is old
/// (not added by the agent).
fn found(path: &str, lines: &[&str]) -> Vec<(Rule, usize)> {
    let old: Vec<bool> = lines.iter().map(|line| line.starts_with('~')).collect();
    let text = lines
        .iter()
        .map(|line| line.trim_start_matches('~'))
        .collect::<Vec<_>>()
        .join("\n");

    scan(path, &text, |i| !old[i])
        .unwrap()
        .iter()
        .map(|finding| (finding.rule, finding.line + 1))
        .collect()
}

#[test]
fn the_dense_lock_reader_gets_air_between_its_steps() {
    let lines = [
        "export function readLock(path: string): Lock {",
        "  const text = fs.readFileSync(path, \"utf8\");",
        "  const lines = text.split(\"\\n\");",
        "  const lock: Lock = { version: 1, entries: {} };",
        "  if (!lines[0].startsWith(\"# lock v\")) {",
        "    throw new Error(`${path}: not a lock file`);",
        "  }",
        "  for (const line of lines.slice(1)) {",
        "    if (!line.trim()) continue;",
        "    const [name, hash] = line.split(\" \");",
        "    lock.entries[name] = hash;",
        "  }",
        "  lock.version = Number(lines[0].slice(8));",
        "  return lock;",
        "}",
    ];

    let findings = found("lock.ts", &lines);

    assert_eq!(
        findings,
        [
            (BeforeBlock, 5),
            (AfterBlock, 8),
            (AfterSetup, 11),
            (AfterBlock, 13),
            (BeforeResult, 14)
        ]
    );
}

#[test]
fn codehead_style_passes_and_its_squeezed_twin_does_not() {
    let spaced = [
        "fn mouse(&mut self, event: MouseEvent) {",
        "    let at = Position::new(event.column, event.row);",
        "    let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));",
        "",
        "    if let Some(overlay) = self.overlays.last_mut() {",
        "        overlay.mouse(event);",
        "        return;",
        "    }",
        "",
        "    if click && self.home_rect.contains(at) {",
        "        self.exit = Exit::Back;",
        "    }",
        "}",
    ];
    let dense: Vec<&str> = spaced.iter().copied().filter(|line| !line.is_empty()).collect();

    assert_eq!(found("view.rs", &spaced), []);
    assert_eq!(found("view.rs", &dense), [(BeforeBlock, 4), (AfterBlock, 8)]);
}

#[test]
fn a_tail_after_6_statements_and_a_short_body() {
    let tail = [
        "fn summary(items: &[Item]) -> String {",
        "    let total = items.len();",
        "    let done = items.iter().filter(|item| item.done).count();",
        "    let late = items.iter().filter(|item| item.late()).count();",
        "    log::debug!(\"summary of {total}\");",
        "    metrics::gauge(\"items\", total);",
        "    metrics::gauge(\"late\", late);",
        "    format!(\"{done}/{total} done, {late} late\")",
        "}",
    ];
    let short = [
        "def area(shape):",
        "    width, height = shape.size",
        "    scale = shape.scale",
        "    return width * height * scale",
    ];

    assert_eq!(found("summary.rs", &tail), [(AfterSetup, 5), (BeforeResult, 8)]);
    assert_eq!(found("area.py", &short), []);
}

#[test]
fn python_go_and_shell_blocks() {
    let python = [
        "def load_users(path):",
        "    rows = read_csv(path)",
        "    users = []",
        "    for row in rows:",
        "        if not row[\"email\"]:",
        "            continue",
        "        users.append(User(row[\"name\"], row[\"email\"]))",
        "    users.sort(key=lambda user: user.name)",
        "    return users",
    ];
    let go = [
        "func readConfig(path string) (*Config, error) {",
        "\tdata, err := os.ReadFile(path)",
        "\tif err != nil {",
        "\t\treturn nil, fmt.Errorf(\"read %s: %w\", path, err)",
        "\t}",
        "\tvar cfg Config",
        "\tif err := json.Unmarshal(data, &cfg); err != nil {",
        "\t\treturn nil, err",
        "\t}",
        "\treturn &cfg, nil",
        "}",
    ];
    let shell = [
        "deploy() {",
        "  local target=\"$1\"",
        "  local tag",
        "  tag=$(git describe --tags)",
        "  if [ -z \"$target\" ]; then",
        "    echo \"target required\" >&2",
        "    return 1",
        "  fi",
        "  for host in $(hosts \"$target\"); do",
        "    ssh \"$host\" \"deploy $tag\"",
        "  done",
        "  echo \"deployed $tag\"",
        "}",
    ];

    assert_eq!(
        found("users.py", &python),
        [(BeforeBlock, 4), (AfterBlock, 7), (AfterBlock, 8)]
    );
    assert_eq!(
        found("config.go", &go),
        // the err check of line 7 uses cfg of line 6: a guard under its variable
        [(AfterBlock, 6), (AfterBlock, 10)]
    );
    assert_eq!(
        found("deploy.sh", &shell),
        [(BeforeBlock, 5), (AfterBlock, 9), (AfterBlock, 12)]
    );
}

#[test]
fn chains_stay_whole_comments_lead_their_group() {
    let chain = [
        "async function save(doc: Doc) {",
        "  try {",
        "    await store.put(doc);",
        "  } catch (error) {",
        "    report(error);",
        "  } finally {",
        "    unlock(doc.id);",
        "  }",
        "  if (doc.dirty) {",
        "    notify(doc.id);",
        "  } else {",
        "    skip(doc.id);",
        "  }",
        "}",
    ];
    let comment = [
        "fn start(&mut self) {",
        "    self.ready = false;",
        "    // a resumed session keeps its history",
        "    if let Some(id) = self.resume.take() {",
        "        self.load(id);",
        "    }",
        "    #[cfg(test)]",
        "    self.trace(\"start\");",
        "}",
    ];

    assert_eq!(found("save.ts", &chain), [(AfterBlock, 9)]);
    assert_eq!(found("start.rs", &comment), [(AboveComment, 3), (AfterBlock, 7)]);
}

#[test]
fn data_and_match_arms_are_no_steps() {
    let data = [
        "const routes = {",
        "  home: \"/\",",
        "  settings: {",
        "    keys: \"/settings/keys\",",
        "  },",
        "  merge: \"/merge\",",
        "};",
    ];
    let arms = [
        "fn label(kind: Kind) -> String {",
        "    match kind {",
        "        Kind::Text => {",
        "            let text = kind.text();",
        "            text.to_string()",
        "        }",
        "        Kind::Empty => String::new(),",
        "    }",
        "}",
    ];

    assert_eq!(found("routes.ts", &data), []);
    assert_eq!(found("label.rs", &arms), []);
}

#[test]
fn only_the_agents_lines_count() {
    let lines = [
        "~fn tick(&mut self) {",
        "~    let now = Instant::now();",
        "~    let due = self.timers.due(now);",
        "~    for timer in due {",
        "~        timer.fire();",
        "~    }",
        "    self.last_tick = now;",
        "~    self.redraw();",
        "~}",
    ];

    assert_eq!(found("tick.rs", &lines), [(AfterBlock, 7)]);
}

#[test]
fn code_in_a_string_stays_as_it_is() {
    let lines = [
        "fn fixture() -> &'static str {",
        "    let code = r#\"",
        "    let a = 1;",
        "    if a {",
        "        go();",
        "    }",
        "    done();",
        "\"#;",
        "    code",
        "}",
    ];

    assert_eq!(found("fixture.rs", &lines), []);
}

#[test]
fn other_files_are_skipped() {
    assert!(scan("Cargo.lock", "a\nb", |_| true).is_none());
    assert!(scan("README.md", "a\nb", |_| true).is_none());
    assert!(scan("app.min.js", "a\nb", |_| true).is_none());
    assert!(
        scan(
            "gen.rs",
            "// @generated by prost\nfn x() {\n    let a = 1;\n    a\n}",
            |_| true
        )
        .is_none()
    );
}

#[test]
fn a_one_line_guard_stays_under_the_line_that_sets_its_variable() {
    let lines = [
        "const select = (index: number) => {",
        "  const rows = list.querySelectorAll('a');",
        "  if (!rows.length) return;",
        "  if (index < 0) return;",
        "  at = (index + rows.length) % rows.length;",
        "};",
        "function other(items: Item[]) {",
        "  const first = items[0];",
        "  if (!items.length) return;",
        "  use(first);",
        "}",
    ];

    let findings = found("select.ts", &lines);

    assert_eq!(findings, [(AfterSetup, 5), (AfterSetup, 9)]);
}

#[test]
fn python_and_shell_guards_stay_under_their_variable() {
    let python = [
        "def load(path):",
        "    rows = read(path)",
        "    if not rows: return []",
        "    rows.sort()",
    ];
    let shell = [
        "deploy() {",
        "  local target=\"$1\"",
        "  [ -z \"$target\" ] && return 1",
        "  echo \"$target\"",
        "}",
    ];

    assert_eq!(found("load.py", &python), [(AfterSetup, 4)]);
    assert_eq!(found("deploy.sh", &shell), [(AfterSetup, 4)]);
}

#[test]
fn a_multi_line_guard_stays_under_its_variable_and_loses_its_blank_line() {
    let lines = [
        "function pick(list: Item[]) {",
        "  const first = list[0];",
        "  if (!first) {",
        "    return;",
        "  }",
        "  use(first);",
        "  const last = list.at(-1);",
        "",
        "  if (!last) return;",
        "",
        "  use(last);",
        "  const rest = list.slice(1);",
        "  if (rest.length) {",
        "    return;",
        "  } else {",
        "    go();",
        "  }",
        "}",
    ];

    let findings = found("pick.ts", &lines);

    assert_eq!(findings, [(AfterBlock, 6), (AboveGuard, 9), (BeforeBlock, 13)]);
}

#[test]
fn the_fix_removes_the_blank_line_above_a_guard() {
    let text = "fn f(list: &[u8]) {\n    let first = list.first();\n\n    if first.is_none() {\n        return;\n    }\n\n    go(first);\n}\n";
    let findings = scan("f.ts", text, |_| true).unwrap();

    let fixed = fix(text, &findings);

    assert_eq!(
        fixed,
        "fn f(list: &[u8]) {\n    let first = list.first();\n    if first.is_none() {\n        return;\n    }\n\n    go(first);\n}\n"
    );
    assert_eq!(scan("f.ts", &fixed, |_| true).unwrap(), []);
}

#[test]
fn the_fix_inserts_blank_lines_and_keeps_line_endings() {
    let text = "fn x() {\r\n    let a = 1;\r\n    if a {\r\n        go();\r\n    }\r\n    done();\r\n}\r\n";
    let findings = scan("x.rs", text, |_| true).unwrap();

    let fixed = fix(text, &findings);

    assert_eq!(
        fixed,
        "fn x() {\r\n    let a = 1;\r\n\r\n    if a {\r\n        go();\r\n    }\r\n\r\n    done();\r\n}\r\n"
    );
    assert_eq!(scan("x.rs", &fixed, |_| true).unwrap(), []);
}

#[test]
fn a_repo_with_its_own_padding_linter_keeps_its_language() {
    let dir = std::env::temp_dir().join(format!("codehead-density-linters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("tests/tidy")).unwrap();
    std::fs::write(dir.join(".golangci.yml"), "linters:\n  enable:\n    - wsl\n").unwrap();
    let linters = own_linters(&dir);

    assert!(linted("main.go", &linters) && linted("src/a.rs", &linters));
    assert!(!linted("app.ts", &linters));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn modes_parse() {
    assert_eq!(Mode::parse("fix"), Some(Mode::Fix));
    assert_eq!(Mode::parse(" note "), Some(Mode::Note));
    assert_eq!(Mode::parse("off"), Some(Mode::Off));
    assert_eq!(Mode::parse("on"), None);
    assert_eq!(Mode::default(), Mode::Fix);
}
