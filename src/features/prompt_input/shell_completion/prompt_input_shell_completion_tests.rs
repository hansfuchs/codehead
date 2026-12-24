use super::*;

fn typed(input: &mut TextArea, text: &str) {
    input.set_text(text);
    input.move_end();
}

fn key(completion: &mut ShellComp, input: &mut TextArea, dir: &Path, code: KeyCode) -> bool {
    completion.key(KeyEvent::new(code, KeyModifiers::NONE), input, dir, &[])
}

/// A project with a justfile, a package.json (pnpm) and a Makefile; 0 fish (deterministic).
fn project(name: &str) -> (PathBuf, ShellComp) {
    let dir = std::env::temp_dir().join(format!("codehead-shellcomp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("justfile"), "set shell := [\"bash\", \"-c\"]\nversion := \"1\"\nalias b := build\n\n# build the app\nbuild target='x': deps\n    cargo build\n\n[private]\nhidden:\n    true\n\n_internal:\n    true\n\n[doc(\"run the tests\")]\n@test *args:\n    cargo test\n").unwrap();
    std::fs::write(
        dir.join("package.json"),
        r#"{"name":"x","scripts":{"dev":"vite","build:web":"vite build","lint":"eslint ."}}"#,
    )
    .unwrap();
    std::fs::write(dir.join("pnpm-lock.yaml"), "").unwrap();
    std::fs::write(dir.join("Makefile"), ".PHONY: all clean\nCC := cc\n# make it all\nall: main.o\n\tcc\nclean: ## remove the build\n\trm -rf out\n%.o: %.c\n\tcc\n").unwrap();
    let completion = ShellComp {
        fish: false,
        catalog: crate::features::prompt_input::shell_completion::CommandCatalog {
            commands: Some(Arc::new(vec!["bunx".into(), "busybox".into(), "cargo".into()])),
            history: Some(Arc::new(vec!["cargo test --release".into(), "cargo build".into()])),
            ..Default::default()
        },

        ..Default::default()
    };

    (dir, completion)
}

#[test]
fn project_files_parse() {
    let (dir, _) = project("parse");
    let found = tasks(&dir.join("sub"));
    let runs: Vec<(&str, &str)> = found
        .iter()
        .map(|task| (task.run.as_str(), task.doc.as_str()))
        .collect();

    assert_eq!(
        runs,
        [
            ("just build", "build the app"),
            ("just test", "run the tests"),
            ("pnpm dev", "vite"),
            ("pnpm build:web", "vite build"),
            ("pnpm lint", "eslint ."),
            ("make all", "make it all"),
            ("make clean", "remove the build")
        ]
    );

    std::fs::remove_file(dir.join("pnpm-lock.yaml")).unwrap();

    assert_eq!(
        tasks(&dir)
            .iter()
            .find(|task| task.name == "dev")
            .map(|task| task.run.as_str()),
        Some("npm run dev")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_first_word_offers_tasks_then_commands_and_tab_takes_one() {
    let (dir, mut completion) = project("first");
    let mut field = TextArea::new(false, "");

    // `! `: 0 dropdown (↑ stays the history's); tab opens the tasks
    typed(&mut field, "! ");

    assert_eq!(
        super::texts(&field, &dir, &mut completion),
        [] as [std::string::String; 0]
    );
    assert!(key(&mut completion, &mut field, &dir, KeyCode::Tab));
    assert_eq!(super::texts(&field, &dir, &mut completion).len(), 7);
    assert_eq!(field.text(), "! just build", "the 1st row in the text");

    // a word: tasks by name, then the commands on PATH
    typed(&mut field, "! bu");

    assert_eq!(
        super::texts(&field, &dir, &mut completion),
        ["just build ", "pnpm build:web ", "bunx ", "busybox "]
    );

    // passive: enter, ↑↓ stay the input's; tab: active on the 1st row, tab / ↓ the next
    assert!(!key(&mut completion, &mut field, &dir, KeyCode::Enter));
    assert!(!key(&mut completion, &mut field, &dir, KeyCode::Down));
    assert!(key(&mut completion, &mut field, &dir, KeyCode::Tab));
    assert_eq!(field.text(), "! just build");
    assert!(key(&mut completion, &mut field, &dir, KeyCode::Tab));
    assert_eq!(field.text(), "! pnpm build:web");
    assert_eq!(
        super::texts(&field, &dir, &mut completion).len(),
        4,
        "the typed word stays the filter"
    );
    assert!(key(&mut completion, &mut field, &dir, KeyCode::Enter));
    assert_eq!(field.text(), "! pnpm build:web ");

    // esc: closed for this word
    typed(&mut field, "! bu");

    assert!(key(&mut completion, &mut field, &dir, KeyCode::Esc));
    assert_eq!(
        super::texts(&field, &dir, &mut completion),
        [] as [std::string::String; 0]
    );
    assert!(!key(&mut completion, &mut field, &dir, KeyCode::Down));

    // a path word: the path dropdown's; out of shell mode: 0 dropdown
    for input in ["! ./bu", "bu", "! cargo \"bu"] {
        typed(&mut field, input);

        assert!(super::texts(&field, &dir, &mut completion).is_empty(), "{input}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_runner_offers_its_tasks_at_once() {
    let (dir, mut completion) = project("runner");
    let mut input = TextArea::new(false, "");

    typed(&mut input, "! just ");

    assert_eq!(super::texts(&input, &dir, &mut completion), ["build ", "test "]);
    assert!(key(&mut completion, &mut input, &dir, KeyCode::Tab));
    assert!(key(&mut completion, &mut input, &dir, KeyCode::Enter));
    assert_eq!(input.text(), "! just build ");

    typed(&mut input, "! pnpm run b");

    assert_eq!(super::texts(&input, &dir, &mut completion), ["build:web "]);

    // 1 row: tab takes it
    typed(&mut input, "! make c");

    assert_eq!(super::texts(&input, &dir, &mut completion), ["clean "]);
    assert!(key(&mut completion, &mut input, &dir, KeyCode::Tab));
    assert_eq!(input.text(), "! make clean ");

    // after `&&`: a new command (its 1st word)
    typed(&mut input, "! make clean && just t");

    assert_eq!(super::texts(&input, &dir, &mut completion), ["test "]);

    typed(&mut input, "! cd sub && te");

    assert_eq!(super::texts(&input, &dir, &mut completion), ["just test "]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_history_suggests_the_rest_and_right_takes_it() {
    let (dir, mut completion) = project("suggest");
    let mut input = TextArea::new(false, "");

    typed(&mut input, "! cargo t");

    assert_eq!(completion.suggestion(&input, &[]).as_deref(), Some("est --release"));

    // the thread's own commands first (newest first)
    let commands = vec!["cargo tree".to_string()];

    assert_eq!(completion.suggestion(&input, &commands).as_deref(), Some("ree"));

    // alt+→: 1 word; →: the rest
    typed(&mut input, "! cargo");

    assert!(completion.accept(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT), &mut input, &[]));
    assert_eq!(input.text(), "! cargo test");
    assert!(completion.accept(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), &mut input, &[]));
    assert_eq!(input.text(), "! cargo test --release");
    assert!(!completion.accept(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), &mut input, &[]));

    // the cursor not at the end: 0 suggestion
    typed(&mut input, "! cargo t");
    input.move_start();

    assert!(completion.suggestion(&input, &[]).is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fish_completes_arguments_with_descriptions() {
    if !crate::infra::paths::on_path("fish") {
        return;
    }

    let rows = fish_complete("git chec", Path::new("/tmp")).unwrap();

    assert!(
        rows.iter()
            .any(|(word, description)| word == "checkout" && !description.is_empty()),
        "{rows:?}"
    );

    let (dir, mut completion) = project("fish");

    completion.fish = true;
    let mut input = TextArea::new(false, "");

    typed(&mut input, "! git chec");

    assert!(super::texts(&input, &dir, &mut completion).contains(&"checkout ".to_string()));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fish_rows_go_with_the_directory_and_with_the_sent_command() {
    let (dir, mut completion) = project("fishrows");
    let mut input = TextArea::new(false, "");

    let known = |completion: &mut ShellComp| {
        completion.fish_dir = dir.clone();
        completion.fish_rows = HashMap::from([("nocmd ".to_string(), vec![("old".to_string(), String::new())])]);
    };

    completion.fish = true;
    typed(&mut input, "!nocmd o");
    known(&mut completion);

    assert_eq!(completion.stale(&context(&input).unwrap()).len(), 1);

    texts(&input, &dir.join("sub"), &mut completion);

    assert!(
        !completion.fish_rows.values().flatten().any(|(text, _)| text == "old"),
        "another directory"
    );

    known(&mut completion);
    texts(&TextArea::new(false, ""), &dir, &mut completion);

    assert!(completion.fish_rows.is_empty(), "sent");

    let _ = std::fs::remove_dir_all(&dir);
}
