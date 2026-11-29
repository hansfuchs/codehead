use super::*;

fn cells_of(cat: Cat, idx: usize, status: Status, time: f32) -> Vec<glyph::Cell> {
    Avatar {
        cat,
        idx,
        eyes: None,
        speed: 1.0,
    }
    .cells(status, time)
}

#[test]
fn every_family_has_over_50_avatars() {
    for group in [Family::Geo, Family::Bio, Family::Space] {
        assert!(family(group).len() >= 50, "{group:?}: {}", family(group).len());
    }

    assert_eq!(Cat::Bio.count(), Cat::BioB.count());
    assert_eq!(Cat::Space.count(), Cat::SpaceB.count());
}

#[test]
fn family_ids_round_trip() {
    for cat in [Cat::Bio, Cat::BioB, Cat::Space, Cat::SpaceB] {
        let avatar = Avatar {
            cat,
            idx: 3,
            eyes: None,
            speed: 0.5,
        };

        assert_eq!(Avatar::parse(&avatar.id()), Some(avatar), "{cat:?}");
    }

    assert_eq!(Avatar::parse("spaceb:9999"), None);
}

#[test]
fn the_picker_skips_the_hidden_regi_but_their_ids_still_load() {
    let slots: Vec<usize> = (0..Cat::Regi.count()).map(|slot| Cat::Regi.index(slot)).collect();

    assert!(!slots.contains(&10) && !slots.contains(&11));
    assert_eq!(slots.len() + 2, regi::all().len());
    assert!(
        slots
            .iter()
            .all(|index| Cat::Regi.index(Cat::Regi.slot(*index)) == *index)
    );
    assert!(Avatar::parse("regi:10").is_some());
}

#[test]
fn a_blocked_avatar_is_warn_yellow() {
    let warn = |color: glyph::Rgb| {
        color.0 > color.2.saturating_add(30)
            && color.1 > color.2.saturating_add(15)
            && (f32::from(color.1) / f32::from(color.0.max(1)) - 170.0 / 224.0).abs() < 0.12
    };

    for cat in CATS {
        for idx in (0..cat.count()).step_by(7) {
            let cells = cells_of(cat, cat.index(idx), Status::Blocked, 0.7);

            assert!(
                cells.iter().filter(|cell| cell.ch != ' ').all(|cell| warn(cell.fg)),
                "{cat:?} {idx}"
            );
        }
    }
}

#[test]
fn the_tractor_beam_shows_only_while_busy() {
    let beam = (0..Cat::Space.count())
        .find(|idx| {
            Cat::Space.index(*idx) == *idx
                && Avatar::parse(&format!("space:{idx}"))
                    .is_some_and(|avatar| avatar.name().starts_with("ufo, tractor beam"))
        })
        .unwrap_or(0);

    let dots = |status: Status| {
        cells_of(Cat::Space, beam, status, 0.4)
            .iter()
            .filter(|cell| ('\u{2800}'..='\u{28FF}').contains(&cell.ch))
            .map(|cell| (cell.ch as u32 - 0x2800).count_ones())
            .sum::<u32>()
    };

    assert!(
        dots(Status::Working) > dots(Status::Idle) + 4,
        "{} vs {}",
        dots(Status::Working),
        dots(Status::Idle)
    );
}

/// Avatar AVATAR's frames (working, 0 / 0.5 / 1 / 1.5 s) as 4 text rows after a title row.
fn frames_text(avatar: Avatar, idx: usize) -> String {
    use std::fmt::Write as _;

    let frames: Vec<Vec<glyph::Cell>> = (0..4)
        .map(|step| avatar.cells(Status::Working, step as f32 * 0.5))
        .collect();
    let mut out = format!("{:03} {}\n", idx + 1, avatar.name());

    for row in 0..HEIGHT {
        let line: Vec<String> = frames
            .iter()
            .map(|cells| {
                cells[row * WIDTH..(row + 1) * WIDTH]
                    .iter()
                    .map(|cell| cell.ch)
                    .collect()
            })
            .collect();

        let _ = writeln!(out, "{}", line.join("  "));
    }

    out
}

/// The frames of every family avatar in the lab's `family-sheet` format, into
/// `$TMPDIR/live-<category>.txt`: diff them against the lab's.
#[test]
#[ignore = "a dump for the lab diff: cargo test --release -- --ignored dump_family_frames"]
fn dump_family_frames() {
    let cats = [
        ("geo", Cat::Geo),
        ("bio", Cat::Bio),
        ("space", Cat::Space),
        ("geob", Cat::GeoB),
        ("biob", Cat::BioB),
        ("spaceb", Cat::SpaceB),
    ];
    let dir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());

    for (name, cat) in cats {
        let out: String = (0..cat.count())
            .map(|idx| {
                let avatar = Avatar {
                    cat,
                    idx,
                    eyes: None,
                    speed: 1.0,
                };

                frames_text(avatar, idx)
            })
            .collect();

        std::fs::write(format!("{dir}/live-{name}.txt"), out).expect("write the dump");
    }
}
