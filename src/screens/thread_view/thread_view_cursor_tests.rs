use super::*;
use ratatui::backend::TestBackend;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into(), "zed".into()];
    view.agents.roster = ["ada", "zed"]
        .iter()
        .map(|name| crate::domain::agents::Agent {
            name: (*name).into(),
            harness: "claude".into(),
            ..Default::default()
        })
        .collect();
    view.sync_order();
    view.agents.spawns.clear();
    view.sync_sequencebars();

    view
}

fn cursor_areas(view: &mut View) -> (Vec<ratatui::layout::Rect>, String) {
    let mut term = Terminal::new(TestBackend::new(200, 50)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buffer = term.backend().buffer().clone();
    let text = (0..50)
        .map(|y| (0..200).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
        .collect();

    (crate::ui::theme::cursor_areas(&buffer), text)
}

/// Every view of a thread, the keys on the prompt and on the view, the menu open: max. 1 area
/// on the accent bg, the 1 place the keys act.
#[test]
fn every_view_has_max_1_cursor() {
    crate::engine::sequences::fixtures::install();

    for pane in Pane::ALL {
        for prompt in [true, false] {
            let mut view = view(&format!("cursor-{}", std::process::id()));

            view.set_pane(pane);
            view.panes.prompt_focus = prompt;
            let (areas, text) = cursor_areas(&mut view);

            assert!(areas.len() <= 1, "{pane:?} prompt={prompt}: {areas:?}\n{text}");
        }
    }

    let mut view = view(&format!("cursor-menu-{}", std::process::id()));

    view.open_menu();
    let (areas, text) = cursor_areas(&mut view);

    assert!(areas.len() <= 1, "menu: {areas:?}\n{text}");
}
