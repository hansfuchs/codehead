use ratatui::crossterm::event::KeyCode::{Down, Left, Right, Up};

use crate::app::App;

fn press(app: &mut App, keys: &[ratatui::crossterm::event::KeyCode]) {
    for key in keys {
        app.key(*key);
    }
}

#[test]
fn right_on_a_tab_bar_opens_the_next_tab() {
    let mut app = App::new();

    press(&mut app, &[Right]);

    assert_eq!(app.nav.leaf(), "experiments/loaders");
}

#[test]
fn down_walks_the_bars_then_the_filters_then_the_page() {
    let mut app = App::new();

    press(&mut app, &[Down, Right, Down, Down]);

    assert_eq!(app.nav.leaf(), "avatars/geo/solid");
    assert_eq!(app.focus, 3);
    press(&mut app, &[Right]);
    assert_eq!(app.status, Some(0));
}

#[test]
fn up_at_the_top_of_a_gallery_goes_back_to_the_filters() {
    let mut app = App::new();
    press(&mut app, &[Down; 7]);
    let page = app.focus;
    let area = ratatui::layout::Rect::new(0, 0, 160, 48);
    app.draw(&mut ratatui::buffer::Buffer::empty(area), area);

    press(&mut app, &[Right, Up]);

    assert_eq!(app.pick(), 1);
    assert_eq!(app.focus, page - 1);
}

#[test]
fn every_page_draws() {
    let mut app = App::new();
    let area = ratatui::layout::Rect::new(0, 0, 160, 48);
    for page in crate::nav::Nav::pages() {
        assert!(app.nav.open(&page), "{page}");
        let mut buf = ratatui::buffer::Buffer::empty(area);
        app.draw(&mut buf, area);
    }
}

#[test]
fn no_shape_leaves_the_box_while_it_moves() {
    let all = crate::avatar::geo::all().len();
    let cut: Vec<usize> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8).map(|k| scope.spawn(move || (k..all).step_by(8).filter(|i| crate::extent(crate::avatar::sdf::Shape::Geo(*i as u16), *i, 0.33) > 1.0).collect::<Vec<_>>())).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });

    assert!(cut.is_empty(), "cut off: {cut:?} (run `just lab fit`)");
}

#[test]
fn every_app_page_has_a_scene_and_every_scene_a_page() {
    let pages: Vec<String> = crate::nav::Nav::pages().into_iter().filter(|page| page.starts_with("app/")).collect();
    let scenes: Vec<String> = crate::stage::SCENES.iter().map(|scene| scene.path.to_string()).collect();

    assert_eq!(pages, scenes);

    for scene in crate::stage::SCENES {
        assert!(!crate::stage::events(scene.keys).is_empty() || scene.keys.is_empty(), "{}", scene.path);
    }
}
