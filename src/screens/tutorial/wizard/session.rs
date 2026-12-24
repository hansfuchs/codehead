//! The wizard's terminal session: enter the screen, the event loop, the tutorial child, leave.

use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{Event, KeyEventKind};

use super::Wizard;

/// `codehead setup [--dry]`.
pub(crate) fn run(dry: bool) -> ! {
    crate::infra::terminal::restore_on_panic();
    crate::infra::terminal::catch_signals();
    let mut out = io::stdout();
    let mut tty = crate::ui::terminal::Tty { enhanced: false };

    if let Err(error) = tty.enter(&mut out) {
        crate::infra::terminal::fail(&format!("terminal: {error}"), 1);
    }

    let mut term = match ratatui::Terminal::new(crate::ui::frames::backend()) {
        Ok(terminal) => terminal,
        Err(error) => {
            tty.leave(&mut out);
            crate::infra::terminal::fail(&format!("terminal: {error}"), 1)
        }
    };

    let mut wizard = Wizard::new(dry);
    let result = run_setup(&mut wizard, &mut tty, &mut out, &mut term);

    finish_setup(dry, out, tty, &(wizard), result)
}

fn finish_setup(
    dry: bool,
    mut out: io::Stdout,
    mut tty: crate::ui::terminal::Tty,
    wizard: &Wizard,
    result: Result<(), io::Error>,
) -> ! {
    tty.leave(&mut out);

    if let Err(error) = result {
        crate::infra::terminal::fail(&format!("terminal: {error}"), 1);
    }

    println!(
        "{}",
        if dry {
            "dry run: 0 changes. a real run would:"
        } else {
            "setup: the writes are not built yet. a real run would:"
        }
    );

    for line in wizard.plan() {
        println!("- {line}");
    }

    std::process::exit(0)
}

fn run_setup(
    wizard: &mut Wizard,
    tty: &mut crate::ui::terminal::Tty,
    out: &mut io::Stdout,
    term: &mut ratatui::Terminal<ratatui::prelude::CrosstermBackend<crate::ui::frames::Frames>>,
) -> io::Result<()> {
    while !wizard.quit {
        // the tutorial: its own process takes the terminal (a sandbox env of its own)
        if wizard.launch {
            launch_tutorial(wizard, tty, out, term)?;
            continue;
        }

        if wizard.tools_state.pending {
            install_tools(wizard, tty, out, term)?;
            continue;
        }

        term.draw(|frame| {
            wizard.draw(frame);
            wizard.draw_picker(frame);
            crate::ui::theme::backdrop(frame.buffer_mut());
        })?;

        read_setup_events(wizard)?;
    }

    Ok(())
}

fn launch_tutorial(
    wizard: &mut Wizard,
    tty: &mut crate::ui::terminal::Tty,
    out: &mut io::Stdout,
    term: &mut ratatui::Terminal<ratatui::prelude::CrosstermBackend<crate::ui::frames::Frames>>,
) -> io::Result<()> {
    wizard.launch = false;
    tty.release(out);
    let child = std::process::Command::new(crate::engine::exe())
        .arg("tutorial")
        .arg(wizard.spec())
        .stderr(std::process::Stdio::piped())
        .spawn();

    let (code, err) = match child {
        Ok(process) => match process.wait_with_output() {
            Ok(output) => (
                output.status.code(),
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ),
            Err(error) => (None, error.to_string()),
        },
        Err(error) => (None, error.to_string()),
    };

    tty.enter(out)?;
    term.clear()?;

    if err.is_empty() {
        wizard.tutorial_ended(code);
    } else {
        wizard.harness_state.note = err.lines().last().unwrap_or_default().to_string();
    }

    Ok(())
}

/// The picked installs run in the plain terminal, so every command and its output shows and sudo can ask.
fn install_tools(
    wizard: &mut Wizard,
    tty: &mut crate::ui::terminal::Tty,
    out: &mut io::Stdout,
    term: &mut ratatui::Terminal<ratatui::prelude::CrosstermBackend<crate::ui::frames::Frames>>,
) -> io::Result<()> {
    use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};

    let picked = wizard.tools_state.picked();
    let trust = wizard.tools_state.trust;

    wizard.tools_state.pending = false;
    tty.release(out);
    ratatui::crossterm::execute!(out, LeaveAlternateScreen)?;

    let tools = |args: &[&str]| {
        std::process::Command::new(crate::engine::exe())
            .arg("tools")
            .args(args)
            .status()
            .is_ok_and(|status| status.success())
    };

    let installed = picked.is_empty() || tools(&[&["install"], picked.as_slice()].concat());
    let trusted = !trust || tools(&["trust"]);

    println!("\nenter: back to setup");
    let _ = io::stdin().read_line(&mut String::new());

    ratatui::crossterm::execute!(out, EnterAlternateScreen)?;
    tty.enter(out)?;
    term.clear()?;
    wizard.tools_state.ran();

    if !(installed && trusted) {
        wizard.harness_state.note = "a step failed: its output is above the setup (scroll back)".into();
    }

    Ok(())
}

fn read_setup_events(wizard: &mut Wizard) -> io::Result<()> {
    // read_ready, not crossterm: a hung-up terminal ends the wizard
    for (event, _) in crate::infra::terminal::read_ready(Duration::from_millis(33)).map_err(io::Error::other)? {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => wizard.key(key),
            Event::Paste(text) => wizard.paste(&text),
            _ => {}
        }

        if wizard.quit {
            break;
        }
    }

    Ok(())
}
