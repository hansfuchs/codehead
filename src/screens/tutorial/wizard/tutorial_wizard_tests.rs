use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// A machine with apt-get and npm: 0 bwrap (a system package), 0 portless (npm installs it).
fn machine() -> (crate::infra::tools::Machine, Option<bool>) {
    let machine = crate::infra::tools::Machine {
        linux: true,
        wayland: true,
        node: 24,
        has: |bin| !matches!(bin, "bwrap" | "portless" | "brew" | "dnf" | "pacman" | "zypper" | "apk"),
    };

    (machine, None)
}

fn setup(dry: bool) -> Wizard {
    Wizard::on(dry, machine)
}

fn text(wizard: &Wizard) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 36)).unwrap();

    terminal.draw(|frame| wizard.draw(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<Vec<_>>()
        .chunks(90)
        .map(<[&str]>::concat)
        .collect::<Vec<_>>()
        .join("\n")
}

fn esc(wizard: &mut Wizard) {
    wizard.key(key(KeyCode::Esc));
}

fn typed(wizard: &mut Wizard, text: &str) {
    for character in text.chars() {
        wizard.key(key(KeyCode::Char(character)));
    }
}

#[test]
fn dry_run_walks_every_screen_and_the_tutorial() {
    let mut wizard = setup(true);

    assert_eq!(wizard.screen, 0, "the dry run shows the harness screen");
    assert!(text(&wizard).contains("harnesses") && text(&wizard).contains("dry run"));

    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Tools);
    assert!(text(&wizard).contains("portless trust") && text(&wizard).contains("sudo apt-get install bubblewrap"));

    wizard.key(key(KeyCode::Enter));

    assert!(!wizard.tools_state.pending, "the dry run installs 0 tools");
    assert!(text(&wizard).contains("home repo") && text(&wizard).contains("codehead/agents/"));

    wizard.key(key(KeyCode::Down));

    // clone: 0 URL → stays, says why
    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Home);
    assert!(wizard.harness_state.note.contains("git URL"));

    wizard.paste("git@github.com:me/home.git\nignored 2nd line");

    assert_eq!(wizard.home_state.paths[1], "git@github.com:me/home.git");

    // home, then spaces (its own tests): enter on each
    wizard.key(key(KeyCode::Enter));
    wizard.key(key(KeyCode::Enter));

    assert_eq!(
        SCREENS[wizard.screen],
        Screen::Crew,
        "dry run: clone still shows the crew"
    );
    assert_eq!(wizard.crew_state.crew.len(), 2, "pair by default");

    wizard.key(key(KeyCode::Right));

    assert_eq!(wizard.crew_state.crew.len(), 3);

    wizard.key(key(KeyCode::Left));

    // typing renames the focused agent at once
    wizard.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    typed(&mut wizard, "1adax");

    assert_eq!(wizard.crew_state.crew[0].name, "ADAX", "letter 1st, upper case");

    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Try);
    assert!(wizard.launch, "the tutorial process starts next");

    // its spec: the crew as typed
    let spec: crate::screens::tutorial::Spec = serde_json::from_str(&wizard.spec()).unwrap();

    assert!(spec.dry && spec.crew[0].name == "ADAX" && spec.crew[1].role == "reviewer");

    // the tutorial ran through: the next screen
    wizard.launch = false;
    wizard.tutorial_ended(Some(crate::screens::tutorial::DONE));

    assert_eq!(SCREENS[wizard.screen], Screen::Next);
    assert!(
        wizard
            .plan()
            .iter()
            .any(|line| line.starts_with("home: git clone git@github.com:me/home.git"))
    );

    wizard.key(key(KeyCode::Enter));

    assert!(wizard.quit);
}

#[test]
fn esc_goes_back_1_screen_from_every_screen_and_state() {
    let mut wizard = setup(true);

    for i in 1..SCREENS.len() {
        wizard.go(i);
    }

    // the tutorial left early (esc esc in its terminal) goes back, as esc; with a typed name or path too
    wizard.go(at(Screen::Try));
    wizard.tutorial_ended(Some(crate::screens::tutorial::BACK));

    assert_eq!(SCREENS[wizard.screen], Screen::Next);

    wizard.go(at(Screen::Try));
    let mut seen = vec![wizard.screen];

    while !wizard.quit {
        assert_screen_back_path(&mut wizard, &mut seen);
    }

    // 0 → 1 → 2 → 3 → 4 → 5 → 6 → (go 5 again) → back the same way
    assert_eq!(seen, vec![5, 6, 5, 4, 3, 2, 1, 0], "{seen:?}");
    assert!(wizard.quit, "esc on the 1st screen quits");
}

fn assert_screen_back_path(wizard: &mut Wizard, seen: &mut Vec<usize>) {
    esc(wizard);

    if !wizard.quit {
        seen.push(wizard.screen);

        if SCREENS[wizard.screen] == Screen::Crew {
            typed(wizard, "Q");
        }

        if SCREENS[wizard.screen] == Screen::Home {
            typed(wizard, "/x");
        }
    }
}

#[test]
fn a_real_run_starting_on_home_quits_on_esc_and_skips_crew_on_clone() {
    let mut wizard = setup(false);
    if wizard.harness_state.installed.is_empty() {
        return; // 0 harness on this machine: the harness screen comes 1st
    }

    assert_eq!(SCREENS[wizard.screen], Screen::Tools, "a tool is missing");

    wizard.spaces_state = spaces::SpacesState::in_dir(spaces_dir("wizard-clone"), Vec::new());
    wizard.go(at(Screen::Home));
    wizard.history.clear();
    wizard.home_state.home = 1;
    wizard.paste("https://github.com/me/home.git");
    wizard.key(key(KeyCode::Enter));
    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Try, "clone: the crew comes from home");

    esc(&mut wizard);

    assert_eq!(SCREENS[wizard.screen], Screen::Spaces, "back over the skipped screen");

    esc(&mut wizard);
    esc(&mut wizard);

    assert!(wizard.quit);
}

/// A spaces dir of its own under the test's temp dir: 0 write to the owner's config.
fn spaces_dir(name: &str) -> std::path::PathBuf {
    crate::infra::fixture::temp_dir(name).join("spaces")
}

#[test]
fn the_spaces_screen_writes_the_shipped_spaces_with_their_accounts() {
    let dir = spaces_dir("wizard-spaces");
    let mut wizard = setup(false);

    wizard.spaces_state = spaces::SpacesState::in_dir(dir.clone(), vec!["codex@work".into(), "claude@other".into()]);
    wizard.go(at(Screen::Spaces));

    assert!(text(&wizard).contains("2 spaces: personal · work"), "{}", text(&wizard));
    assert!(
        text(&wizard).contains("    found: 0 logins · sign in at settings › spaces"),
        "{}",
        text(&wizard)
    );
    assert!(
        wizard
            .plan()
            .iter()
            .any(|line| line.starts_with("spaces: personal · work"))
    );

    wizard.key(key(KeyCode::Enter));

    let work = std::fs::read_to_string(dir.join("work.toml")).unwrap();

    assert_eq!(SCREENS[wizard.screen], Screen::Crew);
    assert!(
        work.contains("\"codex@work\"") && !work.contains("claude@other"),
        "{work}"
    );
    assert!(dir.join("personal.toml").exists());
}

#[test]
fn skip_on_the_spaces_screen_removes_only_the_untouched_shipped_files() {
    let dir = spaces_dir("wizard-spaces-skip");

    crate::domain::spaces::seed(&dir, &[]).unwrap();
    std::fs::write(dir.join("personal.toml"), "name = \"personal\"\nhome = \"~/notes\"\n").unwrap();

    let mut wizard = setup(false);

    wizard.spaces_state = spaces::SpacesState::in_dir(dir.clone(), Vec::new());
    wizard.go(at(Screen::Spaces));
    wizard.key(key(KeyCode::Down));

    assert!(text(&wizard).contains("    skip: 0 spaces, every agent reaches every repo"));

    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Crew);
    assert!(!dir.join("work.toml").exists(), "shipped, untouched: gone");
    assert!(dir.join("personal.toml").exists(), "edited: stays");
}

#[test]
fn the_dry_run_spaces_screen_writes_0_file() {
    let dir = spaces_dir("wizard-spaces-dry");
    let mut wizard = setup(true);

    wizard.spaces_state = spaces::SpacesState::in_dir(dir.clone(), Vec::new());
    wizard.go(at(Screen::Spaces));
    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Crew);
    assert!(!dir.exists());
}

#[test]
fn crew_needs_names_that_differ() {
    let mut wizard = setup(true);

    wizard.go(at(Screen::Crew));
    wizard.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Crew);
    assert!(
        wizard.harness_state.note.contains("needs a name"),
        "{}",
        wizard.harness_state.note
    );

    let other = wizard.crew_state.crew[1].name.clone();

    typed(&mut wizard, &other);
    wizard.key(key(KeyCode::Enter));

    assert!(
        wizard.harness_state.note.starts_with("2 agents named"),
        "{}",
        wizard.harness_state.note
    );

    wizard.key(key(KeyCode::Backspace));
    wizard.key(key(KeyCode::Enter));

    assert_eq!(SCREENS[wizard.screen], Screen::Try);
}

#[test]
fn space_opens_the_avatar_picker_enter_takes_esc_keeps() {
    let mut wizard = setup(true);

    wizard.go(at(Screen::Crew));
    let name = wizard.crew_state.crew[0].name.clone();
    let before = wizard.crew_state.crew[0].avatar.id();

    wizard.key(key(KeyCode::Char(' ')));
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 36)).unwrap();

    terminal.draw(|frame| wizard.draw_picker(frame)).unwrap();

    assert!(terminal.backend().to_string().contains("enter: take · esc: back"));

    // esc closes the picker only
    wizard.key(key(KeyCode::Tab));
    wizard.key(key(KeyCode::Esc));

    assert_eq!(SCREENS[wizard.screen], Screen::Crew);
    assert_eq!(wizard.crew_state.crew[0].avatar.id(), before);

    wizard.key(key(KeyCode::Char(' ')));
    wizard.key(key(KeyCode::Tab));
    wizard.key(key(KeyCode::Right));
    wizard.key(key(KeyCode::Enter));

    assert!(wizard.crew_state.picker.is_none());
    assert_ne!(wizard.crew_state.crew[0].avatar.id(), before);
    assert_eq!(
        wizard.crew_state.crew[0].name, name,
        "0 letters of the picker in the name"
    );
}

#[test]
fn the_tutorial_screen_starts_again_skips_or_quits() {
    let mut wizard = setup(true);

    wizard.go(at(Screen::Try));
    wizard.launch = false;

    // a start that failed: the reason stays on the screen, enter starts again
    wizard.tutorial_ended(None);

    assert!(wizard.harness_state.note.starts_with("tutorial: exit") && text(&wizard).contains("did not start"));

    wizard.key(key(KeyCode::Enter));

    assert!(wizard.launch);

    // tab: skip it
    wizard.key(key(KeyCode::Right));

    assert_eq!(SCREENS[wizard.screen], Screen::Next);

    // ctrl+c ctrl+c in the tutorial's terminal: the wizard ends too
    wizard.go(at(Screen::Try));
    wizard.tutorial_ended(Some(crate::screens::tutorial::QUIT));

    assert!(wizard.quit);
}

#[test]
fn the_tools_screen_installs_only_what_the_owner_picked_and_trusts_only_after_a_yes() {
    let mut wizard = setup(false);

    wizard.go(at(Screen::Tools));

    assert_eq!(wizard.tools_state.picked(), vec!["portless"], "0 root installs picked");
    assert!(!wizard.tools_state.trust, "the CA question starts at no");

    // a system package: space never picks it, the line is the owner's to run
    wizard.key(key(KeyCode::Char(' ')));

    assert_eq!(wizard.tools_state.picked(), vec!["portless"]);
    assert!(wizard.harness_state.note.contains("needs root"));
    assert!(text(&wizard).contains("sudo apt-get install bubblewrap"));

    // the trust question: its own row, its own yes
    wizard.key(key(KeyCode::Down));
    wizard.key(key(KeyCode::Down));
    wizard.key(key(KeyCode::Char(' ')));

    assert!(wizard.tools_state.trust);
    assert!(wizard.plan().iter().any(|line| line.starts_with("portless trust: yes")));

    wizard.key(key(KeyCode::Char(' ')));
    wizard.key(key(KeyCode::Enter));

    assert!(wizard.tools_state.pending, "enter: the picked installs run next");
    assert_eq!(SCREENS[wizard.screen], Screen::Tools);

    // 0 picks, 0 yes: enter goes on, 0 installs
    let mut wizard = setup(false);

    wizard.go(at(Screen::Tools));
    wizard.key(key(KeyCode::Down));
    wizard.key(key(KeyCode::Char(' ')));
    wizard.key(key(KeyCode::Enter));

    assert!(!wizard.tools_state.pending);
    assert_eq!(SCREENS[wizard.screen], Screen::Home);
    assert!(
        wizard
            .plan()
            .contains(&"portless trust: no (0 change to the OS trust store)".to_string())
    );
}

/// The dump's spaces screen: a claude login (`a@example.com`) found for work.
pub(crate) fn spaces_step(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let home = crate::engine::data_dir().join("spaces").join("work").join("claude");
    let mut wizard = setup(true);

    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join(".claude.json"),
        r#"{"oauthAccount":{"emailAddress":"a@example.com","organizationType":"claude_max"}}"#,
    )
    .unwrap();
    wizard.spaces_state = spaces::SpacesState::in_dir(spaces_dir("wizard-dump"), vec!["claude@work".into()]);
    wizard.go(at(Screen::Spaces));

    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| wizard.draw(frame)).unwrap();

    terminal.backend().buffer().clone()
}

#[test]
fn the_spaces_screen_shows_found_logins_under_the_blank_row_not_in_the_choice() {
    let buffer = spaces_step(100, 30);

    let rows: Vec<String> = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim()
                .to_string()
        })
        .collect();

    let skip = rows.iter().position(|row| row.starts_with("skip:")).unwrap();

    let picked = rows
        .iter()
        .position(|row| row.starts_with("2 spaces"))
        .unwrap_or_default();
    let bg = |row: usize| buffer[(buffer.area.width / 2, u16::try_from(row).unwrap_or_default())].bg;

    assert!(rows.contains(&"2 spaces: personal · work".to_string()), "{rows:#?}");
    assert_eq!(
        bg(picked),
        crate::ui::theme::pal().surface1,
        "the picked choice: 1 row bg, 0 chevron"
    );
    assert_ne!(bg(skip), crate::ui::theme::pal().surface1);
    assert_eq!(rows[skip + 1], "", "{rows:#?}");
    assert_eq!(rows[skip + 2], "found: claude a@example.com → work", "{rows:#?}");
}

#[test]
fn a_new_harness_list_gives_the_crew_its_harnesses() {
    let mut wizard = setup(true);

    wizard.harness_state.installed = vec!["gone"];
    wizard.build_crew();
    wizard.go(at(Screen::Harness));
    wizard.key(key(KeyCode::Char('r')));

    assert!(wizard.crew_state.crew.iter().all(|member| member.harness != "gone"));
}

#[test]
fn the_tools_screen_without_a_question_takes_0_yes() {
    let mut wizard = Wizard::on(false, || (machine().0, Some(true)));

    wizard.go(at(Screen::Tools));
    wizard.tools_state.rows.clear();
    wizard.key(key(KeyCode::Char(' ')));

    assert!(!wizard.tools_state.trust, "0 trust row: space picks nothing unseen");
}
