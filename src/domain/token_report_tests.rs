use super::*;
use serde_json::json;

fn event(agent: Option<&str>, kind: Kind) -> Event {
    Event {
        ts: 0,
        agent: agent.map(String::from),
        kind,
    }
}

fn turn_end(input: u64) -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input,
        output: 10,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 0,
        error: None,
    }
}

#[test]
fn prefix_bills_once_per_model_call() {
    let events = vec![
        event(
            None,
            Kind::Prompt {
                from: "owner".into(),
                to: vec!["ada".into()],
                text: "x".repeat(40),
            },
        ),
        event(
            Some("ada"),
            Kind::Prefix {
                system: 400,
                tools: 800,
            },
        ),
        event(
            Some("ada"),
            Kind::Tool {
                id: "t1".into(),
                name: "Read".into(),
                input: json!({}),
            },
        ),
        event(
            Some("ada"),
            Kind::ToolResult {
                id: "t1".into(),
                ok: true,
                output: "y".repeat(80),
            },
        ),
        event(Some("ada"), turn_end(10_000)),
    ];

    let report = report(&Thread::default(), &events);

    let ada = &report.agents[0];

    assert_eq!((ada.calls, ada.turns), (2, 1));
    assert_eq!(
        ada.share(Part::System),
        Share {
            added: 134,
            billed: 268
        }
    );
    assert_eq!(
        ada.share(Part::Tools),
        Share {
            added: 267,
            billed: 534
        }
    );
    assert_eq!(ada.share(Part::Prompts), Share { added: 14, billed: 28 });
    assert_eq!(ada.share(Part::ToolOutput), Share { added: 27, billed: 27 });
    assert_eq!(ada.harness(), 10_000 - 268 - 534 - 28 - 27 - 1);
}

#[test]
fn sequence_steps_and_edits_count_as_notices() {
    let events = vec![
        event(
            None,
            Kind::Prompt {
                from: "owner".into(),
                to: vec!["ada".into()],
                text: format!("[codehead flow: chore · step 1/2: plan]\n\n{}", "z".repeat(60)),
            },
        ),
        event(
            Some("ada"),
            Kind::Edits {
                summary: "owner: a.rs:1".into(),
                size: 400,
            },
        ),
        event(Some("ada"), turn_end(1_000)),
    ];

    let report = report(&Thread::default(), &events);

    // the header's `·`: 2 bytes
    assert_eq!(report.agents[0].share(Part::Notices).added, (104 + 400) / 3);
}

/// The largest tool outputs by the bytes the model got, the tool named by its call.
#[test]
fn the_largest_tool_outputs_come_first_with_their_tool() {
    let tool = |id: &str, name: &str| {
        Event::new(
            Some("ada"),
            Kind::Tool {
                id: id.into(),
                name: name.into(),
                input: serde_json::json!({}),
            },
        )
    };

    let result = |id: &str, bytes: usize| {
        Event::new(
            Some("ada"),
            Kind::ToolResult {
                id: id.into(),
                ok: true,
                output: "x".repeat(bytes),
            },
        )
    };

    let events = [
        tool("1", "Bash"),
        result("1", 3000),
        tool("2", "Read"),
        result("2", 30_000),
        result("3", 30),
    ];

    let text = largest_outputs(&events, 2);

    assert_eq!(text, "largest tool outputs (tokens): Read 10.0k · Bash 1.0k\n");
    assert_eq!(largest_outputs(&[], 2), "");
}

#[test]
fn a_short_id_reports_the_same_rows_as_the_full_one() {
    let thread = Thread::new("t", "do it", std::path::Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();
    crate::engine::store::append(&thread.id, &event(Some("ada"), turn_end(500))).unwrap();

    let full = of_thread(&thread.id).unwrap();

    assert!(full.contains("ada"));
    assert_eq!(of_thread(&thread.id[..thread.id.len() - 1]).unwrap(), full);
}
