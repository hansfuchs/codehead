use super::*;
use std::path::PathBuf;

fn press(form: &mut Form, code: KeyCode, modifiers: KeyModifiers) {
    form.key(KeyEvent::new(code, modifiers));
}

/// ctrl+f, then a name: the focus on that field as you type; esc: the field before again.
#[test]
fn ctrl_f_jumps_to_a_field_by_name() {
    let mut form = Form::new(PathBuf::from("/tmp/codehead-jump-test.toml"));
    let editor = (0..form.plain())
        .find(|&i| form.specs[i].label == "editor")
        .expect("an editor field");

    press(&mut form, KeyCode::Char('f'), KeyModifiers::CONTROL);

    for letter in "editor".chars() {
        press(&mut form, KeyCode::Char(letter), KeyModifiers::NONE);
    }

    assert_eq!(form.focus, editor);
    assert!(
        form.fields.iter().all(|field| !field.text().contains("editor")),
        "0 text typed into a field"
    );

    press(&mut form, KeyCode::Esc, KeyModifiers::NONE);

    assert_eq!(form.focus, 0, "esc: the field before");
    assert!(form.jump.is_none());
}
