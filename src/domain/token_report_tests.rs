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

    let report = report(&Thread::default(), &events, (0, 0));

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
fn flow_steps_and_edits_count_as_notices() {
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

    let report = report(&Thread::default(), &events, (0, 0));

    // the header's `·`: 2 bytes
    assert_eq!(report.agents[0].share(Part::Notices).added, (104 + 400) / 3);
}

#[test]
fn older_logs_get_the_fallback_prefix_per_session() {
    let events = vec![
        event(
            Some("ada"),
            Kind::Session {
                session: "s1".into(),
                model: "m".into(),
            },
        ),
        event(Some("ada"), turn_end(1_000)),
    ];

    let report = report(&Thread::default(), &events, (40, 0));

    assert_eq!(report.agents[0].share(Part::System), Share { added: 14, billed: 14 });
    assert!(render(&report).contains("codehead prompt"));
}
