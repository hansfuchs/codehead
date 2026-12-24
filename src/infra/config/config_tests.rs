use super::host_keys::Bind;
use super::*;

#[test]
fn previews_takes_auto_a_protocol_or_off() {
    for ok in ["auto", "kitty", "iterm2", "sixel", "off"] {
        assert!(validate("previews", ok).is_ok(), "{ok}");
    }

    assert!(
        validate("previews", "on")
            .unwrap_err()
            .contains("auto, kitty, iterm2, sixel or off")
    );
    assert_eq!(parse("previews = \"off\"\n").unwrap().previews.as_deref(), Some("off"));
    assert!(parse("previews = \"yes\"\n").is_err());

    assert_eq!(parse("motion = \"off\"\n").unwrap().motion.as_deref(), Some("off"));
    assert!(parse("motion = \"slow\"\n").is_err());

    for (key, valid) in [("ctrl+n", true), ("F8", true), ("ctrl+a", false)] {
        assert_eq!(
            parse(&format!("[keys]\nnotifications = \"{key}\"\n")).is_ok(),
            valid,
            "{key}"
        );
    }
}

#[test]
fn keys_and_colors_tables_round_trip() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let file =
        parse("[keys]\nmenu = \"ctrl+p\"\ncommand = \"%\"\n[colors]\nscheme = \"amber\"\naccent = \"#112233\"\n")
            .unwrap();

    assert_eq!(
        (
            file.sidebar_key.as_deref(),
            file.command_key.as_deref(),
            file.scheme.as_deref()
        ),
        (Some("ctrl+p"), Some("%"), Some("amber"))
    );
    assert_eq!(file.colors["accent"], "#112233");

    let palette = palette_of(&file);

    assert_eq!(palette.accent, ratatui::style::Color::Rgb(0x11, 0x22, 0x33));
    assert_eq!(palette.text, crate::domain::palette::AMBER.text);

    // written back: same tables; unset keys go
    let mut edited = file.clone();

    edited.set("colors.accent", None);
    edited.set("keys.command", None);
    let text = document(
        "[keys]\nmenu = \"ctrl+p\"\ncommand = \"%\"\n[colors]\nscheme = \"amber\"\naccent = \"#112233\"\n",
        &edited,
    )
    .unwrap();
    let back = parse(&text).unwrap();

    assert_eq!(back, edited);

    for bad in [
        "[keys]\nmenu = \"x\"",
        "[keys]\nmenu = \"ctrl+n\"",
        "[keys]\nmenu = \"F2\"",
        "[keys]\nquick = \"ctrl+n\"",
        "[keys]\nsidebar = \"x\"",
        "[keys]\ncommand = \"#\"",
        "[keys]\ncommand = \"ab\"",
        "[colors]\nscheme = \"pink\"",
        "[colors]\naccent = \"red\"",
        "[colors]\nfoo = \"#000000\"",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }

    let ctrl_p = Bind::parse("ctrl+p").unwrap();

    assert!(ctrl_p.matches(&KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL)));
    assert!(!ctrl_p.matches(&KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE)));

    // cmd+p (super) = ctrl+p
    assert!(ctrl_p.matches(&KeyEvent::new(KeyCode::Char('p'), KeyModifiers::SUPER)));
    assert!(
        Bind::parse("F2")
            .unwrap()
            .matches(&KeyEvent::new(KeyCode::F(2), KeyModifiers::NONE))
    );
}

#[test]
fn parses_keys() {
    let file = parse("notes = \"~/n\"\nprefix = \"job\"").unwrap();

    assert_eq!(file.notes.as_deref(), Some("~/n"));
    assert_eq!(file.prefix.as_deref(), Some("job"));
}

#[test]
fn an_old_file_with_the_dropped_agent_key_still_parses() {
    let file = parse("agent = \"amon\"\nnotes = \"~/n\"").unwrap();

    assert_eq!(file.notes.as_deref(), Some("~/n"));
}

#[test]
fn rejects_unknown_and_non_string() {
    assert!(parse("note = \"x\"").is_err());
    assert!(parse("notes = 1").is_err());
}

#[test]
fn expands_home() {
    let home = home();

    assert_eq!(expand("~/a"), home.join("a"));
    assert_eq!(expand("~"), home);
    assert_eq!(expand("/abs"), PathBuf::from("/abs"));
    assert_eq!(expand("rel"), home.join("rel"));
}

#[test]
fn aliases_parse_resolve_and_expand_at_token_boundaries() {
    let file = parse("[aliases]\n\"project:platform\" = \"~/notes/platform/\"\nshort = \"/tmp/shared\"\n").unwrap();

    assert_eq!(
        alias_path(&file.aliases, "project:platform/reports/a.md"),
        Some(home().join("notes/platform/reports/a.md"))
    );
    assert_eq!(alias_path(&file.aliases, "short/"), Some(PathBuf::from("/tmp/shared/")));
    assert_eq!(alias_path(&file.aliases, "unknown/a"), None);
    assert_eq!(alias_path(&file.aliases, "shorter/a"), None);

    let text = "read `project:platform/a.md`, (short/b.md) https://example.com/short/a";

    assert_eq!(
        expand_with(&file.aliases, text),
        format!(
            "read `{}/a.md`, (/tmp/shared/b.md) https://example.com/short/a",
            home().join("notes/platform").display()
        )
    );

    for invalid in [
        "aliases = 'x'",
        "[aliases]\nwrong = 2",
        "[aliases]\n'bad/name' = '/tmp'",
        "[aliases]\nempty = ''",
    ] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn device_names_are_slugs() {
    assert_eq!(slug("Hanss-MacBook-Pro.local"), "hanss-macbook-pro");
    assert_eq!(slug(" My Mini_2 "), "my-mini-2");
    assert_eq!(slug("..."), "device");
    assert_ne!(host_device(), "");
}

#[test]
fn scopes_route_paths_to_the_device_and_the_rest_to_shared() {
    assert_eq!(scope("home"), Scope::Local);
    assert_eq!(scope("editor"), Scope::Device);
    assert_eq!(scope("harness.codex.command"), Scope::Device);
    assert_eq!(scope("harness.claude.model"), Scope::Shared);
    assert_eq!(scope("colors.accent"), Scope::Shared);

    let mut file = parse("prefix = 'job'\neditor = 'zed'\nhome = '/h'\n[harness.codex]\ncommand = 'x'\nmodel = 'm'\n[aliases]\na = '/tmp'\n").unwrap();

    file.scheme = Some("amber".into());
    let [line, text, directory] = split(&file);

    assert_eq!((line.home.as_deref(), line.prefix.as_deref()), (Some("/h"), None));
    assert_eq!(
        (
            text.prefix.as_deref(),
            text.scheme.as_deref(),
            text.get("harness.codex.model").as_deref()
        ),
        (Some("job"), Some("amber"), Some("m"))
    );
    assert_eq!(
        (
            directory.editor.as_deref(),
            directory.get("harness.codex.command").as_deref(),
            directory.aliases.len()
        ),
        (Some("zed"), Some("x"), 1)
    );

    // split, then merged: the same values
    let mut back = line.clone();

    overlay(&mut back, &text);
    overlay(&mut back, &directory);

    assert_eq!(back, file);
}

#[test]
fn layers_merge_device_over_shared_and_save_each_key_to_its_file() {
    let root = std::env::temp_dir().join(format!("codehead-layers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");

    std::fs::create_dir_all(home.join("codehead/devices")).unwrap();
    let local = root.join("codehead.toml");

    std::fs::write(
        &local,
        format!("home = '{}'\ndevice = 'mbp'\nprefix = 'old'\n", home.display()),
    )
    .unwrap();
    std::fs::write(
        home.join("codehead/settings.toml"),
        "prefix = 'task'\neditor = 'code'\n",
    )
    .unwrap();
    std::fs::write(home.join("codehead/devices/mbp.toml"), "# this mac\neditor = 'zed'\n").unwrap();
    let layers = read_layers(&local).unwrap();
    let merged = layers.merged();

    assert_eq!(
        (
            merged.prefix.as_deref(),
            merged.editor.as_deref(),
            merged.device.as_deref()
        ),
        (Some("task"), Some("zed"), Some("mbp"))
    );

    let mut edited = merged.clone();

    edited.editor = Some("cursor".into());
    edited.messages = Some("lines".into());
    let after = save_layers(&layers, &edited).unwrap();

    assert_eq!(after.merged(), edited);

    let dev = std::fs::read_to_string(home.join("codehead/devices/mbp.toml")).unwrap();

    assert!(dev.contains("# this mac") && dev.contains("cursor"), "{dev}");

    let shared = std::fs::read_to_string(home.join("codehead/settings.toml")).unwrap();

    assert!(shared.contains("lines") && !shared.contains("editor"), "{shared}");

    // codehead.toml: the pointer only (its old prefix: now in shared)
    assert_eq!(after.local.file.prefix, None);

    // a new device: only the pointer changes, the new device's file starts empty
    let mut moved_file = after.merged();

    moved_file.device = Some("mini".into());
    moved_file.editor = Some("idea".into());
    let moved = save_layers(&after, &moved_file).unwrap();

    assert_eq!(moved.local.file.device.as_deref(), Some("mini"));

    let merged = moved.merged();

    // editor: a device key (the save took it out of shared), mini: 0 file yet
    assert_eq!(
        (merged.editor.as_deref(), merged.messages.as_deref()),
        (None, Some("lines"))
    );
    assert!(!home.join("codehead/devices/mini.toml").exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn layers_without_the_codehead_dir_are_codehead_toml_alone() {
    let root = crate::infra::fixture::temp_dir("layers-0");
    let local = root.join("codehead.toml");

    std::fs::write(&local, format!("home = '{}'\nprefix = 'x'\n", root.display())).unwrap();
    let layers = read_layers(&local).unwrap();

    assert!(layers.shared.is_none() && layers.device.is_none());

    let mut file = layers.merged();

    file.editor = Some("zed".into());
    save_layers(&layers, &file).unwrap();

    assert!(std::fs::read_to_string(&local).unwrap().contains("zed"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn saves_preserve_comments_and_reject_external_changes() {
    let dir = std::env::temp_dir().join(format!("codehead-config-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("codehead.toml");
    let base = "# user settings\nnotes = '~/old' # notes comment\nprefix = 'task'\n\n[aliases]\n# shared notes\n\"project:platform\" = '~/old/' # alias comment\n";

    std::fs::write(&path, base).unwrap();
    let mut file = parse(base).unwrap();

    file.notes = Some("~/new".into());
    file.aliases.insert("project:platform".into(), "~/new/".into());
    let saved = save_file(&path, base, &file).unwrap();

    for comment in [
        "# user settings",
        "# notes comment",
        "# shared notes",
        "# alias comment",
    ] {
        assert!(saved.contains(comment), "{saved}");
    }

    assert_eq!(parse(&saved).unwrap(), file);

    std::fs::write(&path, "prefix = 'external'\n").unwrap();

    assert!(
        save_file(&path, &saved, &file)
            .unwrap_err()
            .contains("changed outside codehead")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "prefix = 'external'\n");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prices_parse_per_model_and_saves_keep_them() {
    let text = "prefix = 'ada'\n[prices.\"gpt-6.1-sol\"]\ninput = 1.25\ncached = 0.125\noutput = 10\n[prices.local]\ninput = 0\noutput = 0\n";
    let file = parse(text).unwrap();
    let sol = file.prices["gpt-6.1-sol"];

    assert_eq!(
        (sol.input, sol.cached, sol.output, sol.cache_write),
        (1.25, 0.125, 10.0, 1.25)
    );
    assert_eq!(price_of(&file.prices, "openai/gpt-6.1-sol"), Some(sol));
    assert_eq!(price_of(&file.prices, "gpt-6.1"), None);

    let tokens = Tokens {
        input: 400_000,
        cached: 600_000,
        cache_write: 0,
        output: 100_000,
    };

    assert!((sol.usd(tokens) - 1.575).abs() < 1e-9);

    // a settings save leaves the table as it is
    let mut edited = file.clone();

    edited.prefix = Some("bob".into());
    let saved = document(text, &edited).unwrap();

    assert!(saved.contains("[prices.\"gpt-6.1-sol\"]"), "{saved}");
    assert_eq!(parse(&saved).unwrap().prices, file.prices);

    for broken in [
        "[prices.x]\ninput = 1\n",
        "[prices.x]\ninput = 1\noutput = -2\n",
        "[prices.x]\ninput = 1\noutput = '2'\n",
        "[prices.x]\ninput = 1\noutput = 2\nreasoning = 3\n",
        "prices = 1\n",
    ] {
        assert!(parse(broken).is_err(), "{broken}");
    }
}

#[test]
fn sandbox_takes_os_or_off_network_on_or_allow() {
    let text = "sandbox = \"off\"\nnetwork = \"allow\"\nnetwork_allow = \"crates.io *.npmjs.org\"\n";

    let file = parse(text).unwrap();

    assert_eq!(file.sandbox.as_deref(), Some("off"));
    assert_eq!(file.network.as_deref(), Some("allow"));
    assert_eq!(file.network_allow.as_deref(), Some("crates.io *.npmjs.org"));
    assert!(parse("sandbox = \"docker\"\n").is_err());
    assert!(parse("network = \"off\"\n").is_err());
    assert_eq!(defaults().sandbox.as_deref(), Some("os"));
}

#[test]
fn the_host_keys_have_their_older_key_outside_an_editor() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let alt = |letter| KeyEvent::new(KeyCode::Char(letter), KeyModifiers::ALT);
    let ctrl = |letter| KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);

    assert_eq!(
        (sidebar_key().label, quick_key().label),
        ("alt+t".into(), "alt+m".into())
    );
    assert!(is_sidebar_key(&alt('t')) && is_sidebar_key(&ctrl('p')));
    assert!(is_quick_key(&alt('m')) && is_quick_key(&ctrl('i')));
    assert!(!is_sidebar_key(&alt('m')) && !is_quick_key(&ctrl('p')));
    assert!(!sidebar_key().matches(&ctrl('p')), "the editor's");
}

/// A key on the other's default swaps the 2, never back to ctrl+p; an older key counts only while its setting is unset.
#[test]
fn host_keys_never_collide_and_a_set_key_drops_the_older_one() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let labels = |sidebar: &str, quick: &str| {
        let [sidebar, quick] = host_keys([Bind::parse(sidebar), Bind::parse(quick)]);

        (sidebar.label, quick.label)
    };

    let pair = |sidebar: &str, quick: &str| (sidebar.to_string(), quick.to_string());

    assert_eq!(labels("", ""), pair("alt+t", "alt+m"));
    assert_eq!(labels("", "alt+t"), pair("alt+m", "alt+t"));
    assert_eq!(labels("alt+m", ""), pair("alt+m", "alt+t"));
    assert_eq!(labels("F7", "F7"), pair("F7", "alt+m"));
    assert_eq!(labels("alt+m", "alt+m"), pair("alt+m", "alt+t"));

    let ctrl_p = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(pressed([None, None], SIDEBAR, &ctrl_p));
    assert!(!pressed([Bind::parse("alt+t"), None], SIDEBAR, &ctrl_p));
    assert!(!pressed([None, Bind::parse("ctrl+p")], SIDEBAR, &ctrl_p));
}

/// A downloaded build: the checkout it was built in is not on this machine.
#[test]
fn a_build_without_its_checkout_keeps_notes_in_the_data_dir() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let gone = crate::infra::fixture::temp_dir("app-dir").join("gone");

    assert_eq!(super::values::app_dir_of(here), here);
    assert_eq!(super::values::app_dir_of(&gone), crate::engine::data_dir());
}

#[test]
fn a_terminal_key_another_setting_has_is_refused() {
    let read = |keys: &str| parse(&format!("[keys]\n{keys}")).map(|_| ());

    assert_eq!(read("terminal = \"ctrl+l\""), Ok(()));
    assert_eq!(read("terminal = \"ctrl+t\""), Ok(()));
    assert_eq!(read("sidebar = \"ctrl+t\""), Ok(()), "the default moves away");
    assert_eq!(
        read("quick = \"ctrl+l\"\nterminal = \"ctrl+l\""),
        Err("keys.terminal: ctrl+l is keys.quick".into())
    );
    assert!(read("terminal = \"alt+w\"").is_err());
    assert!(read("terminal = \"ctrl+p\"").is_err(), "the sidebar's older key");
    assert_eq!(read("sidebar = \"F7\"\nterminal = \"ctrl+p\""), Ok(()));
}

#[test]
fn the_terminals_place_and_size_are_read_and_checked() {
    let number = parse("terminals_width = 12").expect("a number loads too");
    let file = parse("terminals = \"bottom\"\nterminals_width = \"12\"").expect("a file");

    assert_eq!(number.get("terminals_width"), file.get("terminals_width"));

    assert_eq!(file.terminals.as_deref(), Some("bottom"));
    assert!(parse("terminals = \"left\"").is_err());
    assert!(parse("terminals_height = \"tall\"").is_err());
}

/// Each plain key that a save writes also reads: a key the parser does not know stops codehead's next start.
#[test]
fn every_plain_key_round_trips() {
    let mut file = File::default();

    let sample = |key: &str| {
        let choices = [
            "x", "on", "off", "auto", "os", "note", "lines", "folded", "read", "right", "haiku", "40", "f8", "alt+y",
            ";", "codehead",
        ];

        choices
            .into_iter()
            .chain(["own=http://localhost:1/v1"])
            .find(|value| validate(key, value).is_ok())
    };

    for key in PLAIN_KEYS.into_iter().filter(|key| !key.contains('.')) {
        file.set(key, sample(key).map(String::from));

        assert!(file.get(key).is_some(), "{key}: 0 sample value");
    }

    let text = document("", &file).unwrap();
    let read = parse(&text).unwrap();

    for key in PLAIN_KEYS {
        assert_eq!(read.get(key), file.get(key), "{key}");
    }

    assert!(parse("density = 'loud'").is_err());
    assert!(parse("[harness.claude]\nlogin_env = 'MY_TOKEN'").is_ok());
}

/// A typo in the settings while codehead runs: the sandbox keeps the rules it had, never the defaults.
#[test]
fn the_sandbox_keeps_its_last_good_settings() {
    let with = |deny: &str| File {
        sandbox_deny: Some(deny.into()),
        ..File::default()
    };
    let mut last = None;

    let first = values::last_good(Err("typo".into()), &mut last, || with("~/start"));
    let good = values::last_good(Ok(with("~/new")), &mut last, File::default);
    let after = values::last_good(Err("typo".into()), &mut last, File::default);

    assert_eq!(first.sandbox_deny.as_deref(), Some("~/start"));
    assert_eq!(good.sandbox_deny, after.sandbox_deny);
    assert_eq!(after.sandbox_deny.as_deref(), Some("~/new"));
}

/// 1 of the 3 files changed outside codehead: 0 file is written, not 1 or 2 of them.
#[test]
fn a_save_of_the_layers_writes_all_files_or_none() {
    let root = crate::infra::fixture::temp_dir("layers-atomic");
    let home = root.join("home/codehead");
    let local = root.join("codehead.toml");

    std::fs::create_dir_all(home.join("devices")).unwrap();
    std::fs::write(
        &local,
        format!("home = '{}'\ndevice = 'mbp'\n", root.join("home").display()),
    )
    .unwrap();
    std::fs::write(home.join("settings.toml"), "prefix = 'task'\n").unwrap();
    std::fs::write(home.join("devices/mbp.toml"), "editor = 'zed'\n").unwrap();
    let layers = read_layers(&local).unwrap();
    let mut edited = layers.merged();

    edited.prefix = Some("feat".into());
    edited.editor = Some("code".into());
    std::fs::write(home.join("settings.toml"), "prefix = 'other'\n").unwrap();

    assert!(save_layers(&layers, &edited).is_err());
    assert_eq!(
        std::fs::read_to_string(home.join("devices/mbp.toml")).unwrap(),
        "editor = 'zed'\n"
    );
}
