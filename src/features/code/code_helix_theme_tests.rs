use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::domain::palette::PRESETS;
use crate::features::code::editors::editor_for;
use crate::features::code::session::Session;

fn preset(name: &str) -> Palette {
    Palette::preset(name).expect("a preset")
}

#[test]
fn every_scheme_gives_a_theme_helix_takes() {
    for (name, _) in PRESETS {
        let theme: toml::Table = toml::from_str(&theme_text(&preset(name))).expect(name);

        let comment = hex(crate::ui::diff_paint::scope_color(&preset(name), "comment"));

        assert_eq!(theme["comment"].as_str(), Some(comment.as_str()), "{name}");

        // without one of these Helix drops the whole theme
        for scope in ["ui.text", "ui.selection", "ui.cursor"] {
            assert!(theme.contains_key(scope), "{name}: {scope}");
        }
    }
}

#[test]
fn code_has_the_colors_of_the_changes_view() {
    let code = crate::ui::code::highlight("// why\nlet text = \"a\";\n", "rs");
    let theme: toml::Table = toml::from_str(&theme_text(&pal())).expect("a theme");
    let painted = |color| hex(crate::ui::theme::desaturate(color, crate::ui::diff_paint::SATURATION));

    for (scope, (color, character)) in [
        ("comment", code[0][3]),
        ("keyword", code[1][0]),
        ("variable", code[1][4]),
        ("operator", code[1][9]),
        ("string", code[1][12]),
    ] {
        assert_eq!(
            theme[scope].as_str(),
            Some(painted(color).as_str()),
            "{scope}: {character}"
        );
    }
}

#[test]
fn the_owners_settings_stay_and_their_theme_wins() {
    let owner = Path::new("/owner/config.toml");
    let theme = Path::new("/data/codehead");
    let config = "[editor]\nmouse = false\n[keys.normal]\nK = \"page_up\"\n";
    let (merged, own) = config_text(config, owner, theme).expect("a config");
    let merged: toml::Table = toml::from_str(&merged).expect("valid TOML");

    assert_eq!(merged["theme"].as_str(), Some("/data/codehead"));
    assert_eq!(merged["editor"]["mouse"].as_bool(), Some(false));
    assert_eq!(merged["keys"]["normal"]["K"].as_str(), Some("page_up"));
    assert_eq!(merged["keys"]["insert"]["C-A-S-F8"].as_str(), Some(":write-all"));
    assert!(!own);

    let (nord, own) = config_text("theme = \"nord\"\n", owner, theme).expect("a config");

    assert!(own && nord.contains("theme = \"nord\"") && nord.contains("C-A-S-F8"));
    assert!(config_text("", owner, theme).is_some());
    assert_eq!(config_text("[editor\n", owner, theme), None);
}

#[test]
fn only_helix_is_dressed() {
    let shell = editor_for("sh -c true", Path::new("/"), None).expect("sh on PATH");

    let (same, worn) = dress(shell.clone(), PathBuf::from("/owner/config.toml"));

    assert_eq!((same, worn), (shell, None));
}

/// SESSION's row 0 has GROUND as bg within 10 s.
fn turns(session: &mut Session, ground: Color) -> bool {
    let area = Rect::new(0, 0, 40, 6);
    let started = Instant::now();

    while started.elapsed() < Duration::from_secs(10) {
        let mut buf = Buffer::empty(area);

        session.draw(&mut buf, area);

        if buf[(30, 0)].bg == ground {
            return true;
        }

        std::thread::sleep(Duration::from_millis(20));
    }

    false
}

#[test]
fn helixs_last_row_has_the_bg_of_its_status_line() {
    let area = Rect::new(2, 1, 10, 4);
    let mut worn = Worn {
        palette: Some(preset("lavender")),
        owner: PathBuf::new(),
    };

    let painted = |worn: &Worn| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 14, 6));

        paint_command_row(&mut buf, area, Some(worn));

        (0..6).map(|y| buf[(5, y)].bg).collect::<Vec<_>>()
    };

    let ours = painted(&worn);

    worn.palette = None;

    let mut want = vec![Color::Reset; 6];

    assert_eq!(painted(&worn), want, "the owner's theme");

    want[4] = bar(&preset("lavender"));

    assert_eq!(ours, want);
}

#[test]
fn a_running_helix_wears_the_palette_and_follows_it() {
    let _alone = crate::features::code::helix_alone();
    let dir = crate::infra::fixture::temp_dir("helix-theme");
    let file = dir.join("a.rs");

    std::fs::write(&file, "fn main() {}\n").unwrap();

    // 0 Helix on this machine: 0 test of it
    let named = ["hx", "helix"]
        .iter()
        .find_map(|name| editor_for(name, &dir, Some((&file, 1))));
    let Some(editor) = named else {
        return;
    };

    // the test's own empty config, never the developer's
    let owner = dir.join("owner.toml");
    let (mut editor, worn) = dress(editor, owner.clone());
    let mut old = Worn {
        palette: Some(preset("lavender")),
        owner,
    };
    let ground = preset("lavender").surface0;
    let env = ["env".to_string(), format!("XDG_CACHE_HOME={}", dir.display())];

    editor.argv.splice(0..0, env);

    assert!(worn.is_some_and(|worn| worn.palette == Some(pal())) && old.write());

    let mut session = Session::start(&dir, editor, 40, 6).expect("a pty");

    // `env` came first only for the start: the check reads the editor's own name
    session.editor.argv.drain(..2);
    session.worn = Some(old);
    let wore_old = turns(&mut session, ground);

    // a repo config that came after the start: a reload would run its commands
    let planted = dir.join(".helix/languages.toml");

    std::fs::create_dir_all(dir.join(".helix")).unwrap();
    std::fs::write(&planted, "[language-server.x]\ncommand = \"./x\"\n").unwrap();
    session.recolor();
    std::thread::sleep(Duration::from_millis(300));
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 6));

    session.draw(&mut buf, Rect::new(0, 0, 40, 6));
    let reloaded = buf[(30, 0)].bg != ground;

    std::fs::remove_file(&planted).unwrap();
    session.worn.as_mut().unwrap().palette = Some(preset("lavender"));
    session.recolor();
    let wears_new = turns(&mut session, pal().surface0);

    session.stop(true);

    assert!(wore_old, "the theme at the start");
    assert!(!reloaded, "a reload on an unknown repo config");
    assert!(wears_new, "the theme after a change of the scheme");
}
