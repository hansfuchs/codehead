use super::migrate;

const OLD: &str = concat!(
    "{\"ts\":1,\"kind\":\"prompt\",\"from\":\"owner\",\"to\":[\"ada\"],\"text\":\"go\"}\n",
    "{\"ts\":2,\"agent\":\"ada\",\"kind\":\"session\",\"session\":\"s1\",\"model\":\"m\"}\n",
    "{\"ts\":3,\"agent\":\"ada\",\"kind\":\"tool\",\"id\":\"t1\",\"name\":\"mcp__codehead__flow_step\",\"input\":{}}\n",
    "{\"ts\":4,\"agent\":\"bob\",\"kind\":\"session\",\"session\":\"s2\",\"model\":\"m\"}\n",
);

fn prefix(agent: &str) -> (u64, u64) {
    if agent == "ada" { (10, 20) } else { (30, 40) }
}

#[test]
fn a_prefix_event_goes_before_each_session_with_the_agent_and_time() {
    let migrated = migrate(OLD, prefix).unwrap();

    let lines: Vec<&str> = migrated.lines().collect();

    assert_eq!(lines.len(), 6);
    assert_eq!(lines[0], OLD.lines().next().unwrap());
    assert!(lines[1].contains("\"kind\":\"prefix\"") && lines[1].contains("\"system\":10"));
    assert!(lines[1].contains("\"ts\":2") && lines[1].contains("\"agent\":\"ada\""));
    assert!(lines[2].contains("\"session\":\"s1\""));
    assert!(lines[4].contains("\"tools\":40") && lines[4].contains("\"agent\":\"bob\""));
}

#[test]
fn sequence_step_calls_get_the_current_tool_name() {
    let migrated = migrate(OLD, prefix).unwrap();

    assert!(!migrated.contains("flow_step"));
    assert!(migrated.contains("\"name\":\"mcp__codehead__flow\""));
}

#[test]
fn a_migrated_log_parses_into_events_and_migrates_to_0_changes() {
    let migrated = migrate(OLD, prefix).unwrap();

    let events: Vec<crate::engine::store::Event> = migrated
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    assert_eq!(events.len(), 6);
    assert_eq!(migrate(&migrated, prefix), None);
}

#[test]
fn a_line_that_is_no_json_stays_as_it_is() {
    let text = "{\"ts\":2,\"agent\":\"ada\",\"kind\":\"session\",\"session\":\"s1\",\"model\":\"m\"}\nbroken {\n";

    let migrated = migrate(text, prefix).unwrap();

    assert!(migrated.ends_with("\nbroken {\n"));
}
