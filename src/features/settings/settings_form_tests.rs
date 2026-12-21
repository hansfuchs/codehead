use super::*;
use crate::features::settings::settings_fixture_tests::{form, on, saved};

#[test]
fn a_value_applies_to_the_file_at_once() {
    let (directory, mut form) = form("apply");
    let messages = on(&mut form, "messages");

    let applied = form.set(messages, " lines ");

    assert!(applied);
    assert_eq!(form.values[messages], "lines");
    assert_eq!(form.status, "messages: applied");
    assert!(saved(&directory).contains("lines"));
    assert!(saved(&directory).contains("# config"));
    assert!(form.take_applied().is_some());
    assert!(form.take_applied().is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_invalid_value_writes_nothing() {
    let (directory, mut form) = form("invalid");
    let messages = on(&mut form, "messages");
    let before = saved(&directory);

    let applied = form.set(messages, "boxes");

    assert!(!applied);
    assert_eq!(form.values[messages], "");
    assert!(form.error);
    assert_eq!(form.status, "not applied: messages: bubbles or lines, not boxes");
    assert_eq!(saved(&directory), before);
    assert!(form.take_applied().is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_empty_value_is_the_default_again() {
    let (directory, mut form) = form("default");
    let notes = on(&mut form, "notes");

    form.set(notes, "");

    assert_eq!(form.status, "notes: default");
    assert!(!saved(&directory).contains("~/notes"));
    assert_eq!(form.changed(), 1);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn every_unset_setting_names_what_holds() {
    let (directory, mut form) = form("defaults");

    let named = |form: &mut Form, key: &str| {
        let at = on(form, key);

        form.default_of(at)
    };

    assert_eq!(named(&mut form, "messages"), "bubbles");
    assert_eq!(named(&mut form, "home"), "none");
    assert_eq!(named(&mut form, "sandbox_access"), "read");
    assert_eq!(named(&mut form, "sandbox_deny"), "~/.ssh, ~/.aws, ~/.config/gh");
    assert_eq!(named(&mut form, "sandbox_read"), "none");
    assert!(named(&mut form, "colors.accent").ends_with("(ember)"));
    assert!((0..form.specs.len()).all(|i| !form.default_of(i).is_empty()));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_aliases_are_1_setting_with_pairs() {
    let (directory, mut form) = form("aliases");
    let aliases = on(&mut form, "aliases");

    let held = form.values[aliases].clone();
    let twice = form.set(aliases, "docs=~/docs/\ndocs=~/other/");
    let added = form.set(aliases, "docs=~/docs/\nwork=~/work/");

    assert_eq!(held, "docs=~/docs/");
    assert!(!twice);
    assert!(added);
    assert!(saved(&directory).contains("work"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_section_holds_its_settings_only() {
    let (directory, mut form) = form("sections");

    form.open_section(1);

    let shown: Vec<&str> = form.visible().into_iter().map(|i| form.specs[i].key).collect();

    assert_eq!(shown, ["repo", "prefix", "ports", "lean_code", "density", "comments"]);
    assert_eq!(form.focus, form.sections[1].start);

    form.changed_only = true;
    form.focus_input();

    let changed: Vec<&str> = form.visible().into_iter().map(|i| form.specs[i].key).collect();

    assert_eq!(changed, ["notes", "aliases"]);
    assert_eq!(form.specs[form.focus].key, "notes");

    let _ = std::fs::remove_dir_all(directory);
}

/// Each section opens on its own first setting: a new setting moves the starts below it.
#[test]
fn a_section_starts_at_its_first_setting() {
    let firsts: Vec<(&str, &str)> = crate::features::settings::schema::SECTIONS
        .iter()
        .map(|section| {
            (
                section.title,
                crate::features::settings::schema::SPECS[section.start].key,
            )
        })
        .collect();

    assert_eq!(
        firsts,
        [
            ("paths", "notes"),
            ("new threads", "repo"),
            ("thread view", "messages"),
            ("side jobs", "classify"),
            ("sandbox", "sandbox"),
            ("sandbox paths", "sandbox_write"),
            ("keys", "keys.sidebar"),
            ("colors", "colors.scheme"),
        ]
    );
}
