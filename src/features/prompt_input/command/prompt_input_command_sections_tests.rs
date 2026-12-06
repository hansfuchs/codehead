use super::*;

fn typed(text: &str) -> TextArea {
    let mut input = TextArea::new(false, "");

    input.set_text(text);
    input.move_end();
    input
}

fn thread_command() -> Command {
    let row = |name: &str, state: SandboxState| SandboxRow {
        name: name.into(),
        state,
    };

    Command {
        can_branch: true,
        agents: vec![
            row("ada", SandboxState::Inside),
            row("bob", SandboxState::Outside),
            row("eve", SandboxState::Off),
        ],
        ..Command::default()
    }
}

/// The dropdown of TEXT in a 100 x 40 screen, the prompt in its last 4 rows.
fn drawn(command: &mut Command, input: &mut TextArea) -> String {
    command.settle(&input.text()[1..]);

    screen(command, input, 100, 40, Rect::new(0, 36, 100, 4))
}

#[test]
fn a_thread_view_draws_its_commands_in_labelled_sections() {
    let mut command = thread_command();
    let mut input = typed(">");

    let area = drawn(&mut command, &mut input);
    let labels: Vec<&str> = area
        .lines()
        .filter(|line| line.starts_with("├─ "))
        .map(|line| line.split_whitespace().nth(1).unwrap_or_default())
        .collect();

    // the 1st section's label on the top border: 0 title, 0 extra line
    assert_eq!(labels, ["thread", "agents"], "{area}");
    assert!(area.contains("┌ context ") && !area.contains("commands"), "{area}");
    assert!(
        area.contains("│ sandbox ") && area.contains("exit the sandbox: per agent"),
        "{area}"
    );

    // the labels are 0 rows: a click lands on commands only
    assert_eq!(command.rows.len(), 12);
}

#[test]
fn the_task_screen_draws_context_and_task_only() {
    let mut command = Command {
        issues: true,
        ..Command::default()
    };
    let mut input = typed(">");

    let area = drawn(&mut command, &mut input);

    assert!(area.contains("┌ context ") && area.contains("├─ task "), "{area}");
    assert!(!area.contains("├─ thread ") && !area.contains("├─ agents "), "{area}");
    assert!(area.contains("│ issue ") && area.contains("│ projects "), "{area}");
    assert!(!area.contains("│ sandbox "), "{area}");
}

#[test]
fn arrows_step_over_the_labels() {
    let mut command = thread_command();
    let mut input = typed(">");

    command.settle("");

    // mention, skills, (thread), branch, handoff: 3 steps down
    for _ in 0..3 {
        assert!(key(&mut command, &mut input, KeyCode::Down));
    }

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(command.action.take(), Some(Action::Handoff));

    // up from the 1st row: the last one, `sandbox` (its own level)
    input = typed(">");
    command.settle("");

    assert!(key(&mut command, &mut input, KeyCode::Up));
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(command.path, [Level::Sandbox]);
}

#[test]
fn a_filter_hides_the_sections_without_a_match() {
    let mut command = thread_command();
    let mut input = typed(">comp");

    let area = drawn(&mut command, &mut input);

    assert!(area.contains("┌ agents ") && area.contains("│ compact "), "{area}");
    assert!(
        !area.contains("─ context ") && !area.contains("─ thread ") && !area.contains("┌ context "),
        "{area}"
    );

    // `>r`: branch (thread) above reload (agents), the cursor on the best match
    input = typed(">r");
    command.settle("r");

    assert_eq!(menu(Level::Commands, "r", &command), [BRANCH, RELOAD]);
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(command.action.take(), Some(Action::Reload));
}

#[test]
fn sandbox_offers_each_agent_of_the_thread_and_all_of_them() {
    let mut command = thread_command();
    let mut input = typed(">sandbox");

    command.settle("sandbox");

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.path.as_slice()),
        (">", &[Level::Sandbox][..])
    );

    let area = drawn(&mut command, &mut input);

    for row in ["ada", "bob", "eve", "all agents"] {
        assert!(area.contains(&format!("│ {row} ")), "{row}: {area}");
    }

    assert!(
        area.contains("sandboxed") && area.contains("outside") && area.contains("0 sandbox: profile / setting"),
        "{area}"
    );
    assert!(area.contains("2 of 3 outside"), "{area}");

    // bob: the 2nd row; the `>` goes, the view runs it
    assert!(key(&mut command, &mut input, KeyCode::Down));
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("", Some(Action::Sandbox(Some(1))))
    );

    // `all agents`: the last row
    input = typed(">sandbox");
    command.settle("sandbox");
    key(&mut command, &mut input, KeyCode::Enter);
    command.settle("");
    key(&mut command, &mut input, KeyCode::Up);

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(command.action.take(), Some(Action::Sandbox(None)));
}
