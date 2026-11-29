use super::*;

fn machine(has: fn(&str) -> bool) -> Machine {
    Machine {
        linux: true,
        wayland: true,
        node: 24,
        has,
    }
}

#[test]
fn optional_tools_share_1_note_and_needed_things_get_their_own() {
    let bare = machine(|bin| bin == "apt-get");

    let found = problems(&bare, 0, Some("bwrap not installed".into()));

    let keys: Vec<&str> = found.iter().map(|problem| problem.key.as_str()).collect();

    assert_eq!(keys, ["harness", "sandbox", "git", "optional"]);
    assert_eq!(found[1].text, "bwrap not installed: agents run unsandboxed");
    assert_eq!(found[1].command, "sudo apt-get install bubblewrap");
    assert_eq!(found[2].command, "sudo apt-get install git");
    assert!(found[3].text.contains("portless") && !found[3].text.contains("bwrap"));
    assert_eq!(found[3].command, "codehead tools");
}

#[test]
fn a_complete_machine_has_0_notes() {
    let complete = machine(|_| true);

    assert!(problems(&complete, 1, None).is_empty());
}

#[test]
fn a_system_note_keeps_its_time_and_carries_its_command() {
    let problem = || Problem {
        key: "optional".into(),
        title: "2 optional tools missing".into(),
        text: "yazi, rtk".into(),
        command: "codehead tools".into(),
    };

    let notes = stamp(vec![problem()]);

    assert_eq!(notes[0].kind, Kind::System);
    assert_eq!(notes[0].thread, "", "0 thread: the machine");
    assert_eq!(notes[0].text, "yazi, rtk → codehead tools");
    assert_eq!(notes[0].comment, "codehead tools", "enter copies it");
}
