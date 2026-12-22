use super::*;

fn event(kind: MouseEventKind, modifiers: KeyModifiers) -> MouseEvent {
    MouseEvent {
        kind,
        column: 0,
        row: 0,
        modifiers,
    }
}

fn reporting() -> TermMode {
    TermMode::SGR_MOUSE | TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_DRAG
}

#[test]
fn clicks_and_drags_are_sgr_reports_at_1_based_cells() {
    let none = KeyModifiers::NONE;
    let cases = [
        (event(MouseEventKind::Down(MouseButton::Left), none), "\x1b[<0;5;3M"),
        (event(MouseEventKind::Up(MouseButton::Left), none), "\x1b[<0;5;3m"),
        (event(MouseEventKind::Drag(MouseButton::Left), none), "\x1b[<32;5;3M"),
        (
            event(MouseEventKind::Down(MouseButton::Right), KeyModifiers::CONTROL),
            "\x1b[<18;5;3M",
        ),
        (event(MouseEventKind::ScrollDown, none), "\x1b[<65;5;3M"),
    ];

    for (mouse, want) in cases {
        let bytes = mouse_bytes(mouse, 4, 2, reporting());

        assert_eq!(bytes.as_deref(), Some(want.as_bytes()), "{mouse:?}");
    }
}

#[test]
fn motion_goes_out_only_when_asked() {
    let moved = event(MouseEventKind::Moved, KeyModifiers::NONE);

    let quiet = mouse_bytes(moved, 0, 0, reporting());
    let asked = mouse_bytes(moved, 0, 0, reporting() | TermMode::MOUSE_MOTION);

    assert_eq!(quiet, None);
    assert_eq!(asked.as_deref(), Some(&b"\x1b[<35;1;1M"[..]));
}

#[test]
fn the_wheel_without_reports_is_arrows_on_the_alternate_screen() {
    let wheel = event(MouseEventKind::ScrollUp, KeyModifiers::NONE);
    let pager = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;

    let arrows = mouse_bytes(wheel, 0, 0, pager);
    let shell = mouse_bytes(wheel, 0, 0, TermMode::empty());

    assert_eq!(arrows.as_deref(), Some(&b"\x1b[A\x1b[A\x1b[A"[..]));
    assert_eq!(shell, None);
}
