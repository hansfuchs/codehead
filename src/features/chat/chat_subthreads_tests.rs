use super::*;

/// A running sub-thread (and its held messages): 0 chat rows. Its end: a message of its agent
/// tagged `subthread`, with its result (a box of its own, 0 merge with the agent's messages).
#[test]
fn a_sub_thread_shows_in_the_chat_only_at_its_end_as_its_agents_message() {
    let mut thread = Thread::default();
    let sub = |agent: Option<&str>, state: &str, text: &str| Event {
        ts: 1_795_090_200_000,
        agent: agent.map(String::from),
        kind: Kind::SubThread {
            id: "k1".into(),
            title: "commit the changes".into(),
            state: state.into(),
            text: text.into(),
        },
    };

    thread.push(&sub(None, "running", "@ada · commit the changes"));
    thread.push(&sub(None, "held", "messages wait"));

    assert!(thread.items.is_empty(), "{:?}", thread.items);

    thread.push(&Event {
        ts: 1_795_090_200_000,
        agent: Some("ada".into()),
        kind: Kind::Text {
            text: "own message".into(),
        },
    });
    thread.push(&sub(Some("ada"), "done", "## Result\n3 commits made"));
    thread.push(&sub(None, "failed", "its host ended before its agents were done"));

    assert!(matches!(&thread.items[1], Item::Kid { agent, state, .. } if agent == "ada" && state == "done"));
    assert!(matches!(&thread.items[2], Item::Kid { agent, .. } if agent == KID));

    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };

    assert_ends_as_messages(&thread, fold);
}

fn assert_ends_as_messages(thread: &Thread, fold: Fold<'_>) {
    for look in [Look::Bubbles, Look::Lines] {
        let dump = text(&draw(thread, look, 70, &Colors::new(), &[], &fold, &Picker::default()));
        let rows: Vec<&str> = dump.lines().collect();
        let head = rows
            .iter()
            .position(|row| row.contains("ada") && row.contains(" subthread") && !row.contains("failed"))
            .unwrap_or_else(|| panic!("{look:?}\n{dump}"));

        // the name: bubbles in the box's last row (its text above), lines on top
        let body = if look == Look::Bubbles {
            &rows[..head]
        } else {
            &rows[head + 1..]
        };

        assert!(
            body.iter().any(|row| row.contains("↳ “commit the changes”"))
                && body.iter().any(|row| row.contains("3 commits made")),
            "{look:?}\n{dump}"
        );
        assert!(
            rows.iter().any(|row| row.contains("subthread")
                && row.contains("· failed")
                && !row.contains("subthread subthread"))
                && dump.contains("host ended"),
            "{look:?}\n{dump}"
        );
        assert!(
            !dump.contains("started") && !dump.contains("messages wait"),
            "{look:?}\n{dump}"
        );

        if look == Look::Bubbles {
            assert_eq!(
                rows.iter().filter(|row| row.trim() == clock(1_795_090_200_000)).count(),
                3,
                "own box per end: {dump}"
            );
        }
    }
}
