use super::*;
use ratatui::backend::TestBackend;

use crate::domain::sandbox_access::{Level, Template};

fn view(name: &str) -> (View, PathBuf) {
    let root = std::env::temp_dir().join(format!("codehead-access-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    std::fs::create_dir_all(&root).unwrap();
    let thread = store::Thread::new(name, "task", &root, vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();

    (View::new(&thread.id, &root, name, tx), root)
}

fn key(view: &mut View, code: KeyCode) {
    view.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_menus_access_item_opens_the_panel_and_enter_saves_the_thread_access() {
    let (mut view, root) = view("menu");

    view.menu_action(crate::screens::quick_menu::Action::Command(19));
    let drawn = screen(&mut view);

    // from the default `read`: 1 right is `private`
    key(&mut view, KeyCode::Right);
    key(&mut view, KeyCode::Enter);

    let saved = store::load(&view.id).unwrap().access;

    assert!(drawn.contains("sandbox access · menu"), "{drawn}");
    assert!(drawn.contains("this thread's repo"), "{drawn}");
    assert!(view.access_panel.is_none());
    assert_eq!(saved.template, Some(Template::Private));
    assert!(view.toast.as_ref().is_some_and(|(text, _)| text.contains("private")));

    let _ = store::delete(&view.id);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_panel_takes_the_keys_and_esc_leaves_the_record_as_it_was() {
    let (mut view, root) = view("esc");

    view.open_access();
    key(&mut view, KeyCode::Char(' '));
    key(&mut view, KeyCode::Esc);

    let saved = store::load(&view.id).unwrap().access;

    assert!(view.access_panel.is_none());
    assert!(saved.is_empty());
    assert_eq!(view.prompt.input.text(), "");

    let _ = store::delete(&view.id);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_click_on_a_path_row_steps_its_level() {
    let (mut view, root) = view("click");
    let extra = root.join("extra");

    std::fs::create_dir_all(&extra).unwrap();
    store::update(&view.id, |thread| thread.access.set(&extra, Some(Level::Read))).unwrap();
    view.open_access();
    let drawn = screen(&mut view);
    let line = drawn.lines().position(|line| line.contains(" extra ")).unwrap() as u16;

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 40,
        row: line,
        modifiers: KeyModifiers::NONE,
    });
    key(&mut view, KeyCode::Enter);

    assert_eq!(store::load(&view.id).unwrap().access.rule(&extra), Some(Level::Hidden));

    let _ = store::delete(&view.id);
    let _ = std::fs::remove_dir_all(root);
}
