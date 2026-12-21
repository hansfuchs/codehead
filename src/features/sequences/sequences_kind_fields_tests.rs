use super::{kind_fields, store_kind_fields};
use crate::engine::sequences::parse_sequence;

fn round_trip(toml: &str) -> crate::engine::sequences::Node {
    let node = parse_sequence("edit", toml).unwrap().steps.remove(0);
    let fields: Vec<(&str, String)> = kind_fields(&node)
        .into_iter()
        .map(|(label, area, _)| (label, area.text()))
        .collect();
    let mut stored = node.clone();

    store_kind_fields(
        |label| {
            fields
                .iter()
                .find(|(name, _)| *name == label)
                .map_or_default(|(_, text)| text.clone())
        },
        &mut stored,
    );

    assert_eq!(stored, node);

    stored
}

#[test]
fn every_kind_reads_back_what_its_fields_show() {
    round_trip(
        "name = \"e\"\n[[step]]\nwhen = { checks = \"passed\", review = \"pass\" }\nyes = \"ship\"\nelse = { to = \"implement\", max = 2 }\n",
    );
    round_trip("name = \"e\"\n[[step]]\nask = \"ship?\"\nskip_when = { checks = \"passed\" }\n");
    round_trip("name = \"e\"\n[[step]]\nrun = \"tests\"\n");
    round_trip("name = \"e\"\n[[step]]\ndo = \"pr\"\n");
    round_trip("name = \"e\"\n[[step]]\ntext = \"review\"\nagent = \"DNA\"\noutput = \"verdict\"\n");
}

#[test]
fn a_typed_guest_loses_its_at_and_a_bare_fact_means_passed() {
    let mut node = parse_sequence("edit", "name = \"e\"\n[[step]]\ntext = \"review\"\n")
        .unwrap()
        .steps
        .remove(0);

    store_kind_fields(
        |label| {
            if label == "agent" {
                "@DNA".to_string()
            } else {
                String::new()
            }
        },
        &mut node,
    );

    assert_eq!(node.agent.as_deref(), Some("DNA"));
    assert_eq!(super::parse_facts("checks, review pass")["checks"], "passed");
}
