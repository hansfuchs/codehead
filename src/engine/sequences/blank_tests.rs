use super::super::{Kind, Library, parse_sequence, resolve};
use super::kind_node;

const SHIP: &str = "name = \"ship\"\n[[step]]\ntext = \"implement it\"\n[[step]]\nrun = \"checks\"\n[[step]]\ntext = \"review it\"\noutput = \"verdict\"\n";

fn added(toml: &str, kinds: &[Kind]) -> Vec<crate::engine::sequences::Resolved> {
    let lib = Library::default();
    let mut sequence = parse_sequence("ship", toml).unwrap();

    for kind in kinds {
        let at = sequence.steps.len();
        let node = kind_node(*kind, &mut sequence, &lib, at).unwrap();

        sequence.steps.push(node);
    }

    resolve(&sequence, &lib)
}

#[test]
fn an_if_and_a_gate_read_the_check_and_the_verdict_above_and_the_sequence_still_resolves() {
    let nodes = added(SHIP, &[Kind::If, Kind::Gate, Kind::Action]);

    let errors: Vec<_> = nodes.iter().flat_map(|node| node.errors.clone()).collect();

    assert_eq!(errors, Vec::<String>::new());

    let branch = nodes[3].branch.clone().unwrap();

    assert_eq!(branch.when, [(1, "passed".to_string()), (2, "pass".to_string())]);
    assert_eq!(branch.otherwise, Some((0, 3)), "else: implement, never the reviewer");
    assert_eq!(nodes[4].kind, Kind::Gate);
    assert_eq!(nodes[5].kind, Kind::Action);
}

#[test]
fn an_else_skips_a_verdict_step_and_a_guest_right_above() {
    let review_last =
        "name = \"s\"\n[[step]]\ntext = \"implement it\"\n[[step]]\ntext = \"review it\"\noutput = \"verdict\"\n";
    let guest = "name = \"s\"\n[[step]]\ntext = \"implement it\"\n[[step]]\nrun = \"checks\"\n[[step]]\ntext = \"help\"\nagent = \"DNA\"\n";

    for toml in [review_last, guest] {
        let nodes = added(toml, &[Kind::If]);

        assert_eq!(
            nodes.last().unwrap().branch.clone().unwrap().otherwise,
            Some((0, 3)),
            "{toml}"
        );
    }
}

#[test]
fn an_if_with_nothing_to_read_is_refused_with_the_fix() {
    let lib = Library::default();
    let mut sequence = parse_sequence("s", "name = \"s\"\n[[step]]\ntext = \"implement it\"\n").unwrap();

    let refused = kind_node(Kind::If, &mut sequence, &lib, 0);

    assert_eq!(
        refused.unwrap_err(),
        "an if reads a check or a verdict step: add one above"
    );
    assert!(kind_node(Kind::If, &mut sequence, &lib, 1).is_err());
}

#[test]
fn a_new_check_gets_a_free_id() {
    let mut sequence = parse_sequence("ship", SHIP).unwrap();

    sequence.steps[1].id = Some("checks".to_string());

    let check = kind_node(Kind::Check, &mut sequence, &Library::default(), 3).unwrap();

    assert_eq!(check.id.as_deref(), Some("checks-2"));
    assert_eq!(check.kinds.run.as_deref(), Some("checks"));
}
