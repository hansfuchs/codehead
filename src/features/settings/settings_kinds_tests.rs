use super::*;

fn entries_of(kind: Kind) -> Entries {
    kind.entries().unwrap()
}

#[test]
fn a_list_splits_as_the_file_joins_it() {
    let spaced = entries_of(list("host", "hosts", ""));
    let comma = entries_of(MODELS);

    let hosts = split("  *.npmjs.org   localhost:4000 ", spaced);
    let models = split("opus, sonnet 4 ,,haiku", comma);

    assert_eq!(hosts, ["*.npmjs.org", "localhost:4000"]);
    assert_eq!(models, ["opus", "sonnet 4", "haiku"]);
    assert_eq!(join(&hosts, spaced), "*.npmjs.org localhost:4000");
    assert_eq!(join(&models, comma), "opus, sonnet 4, haiku");
}

#[test]
fn pairs_keep_a_comma_in_an_alias_target() {
    let aliases = split_pairs("docs=~/a,b/\nwork = ~/work/", true);
    let endpoints = split_pairs("box=http://box:8080/v1, bare", false);

    assert_eq!(
        aliases,
        [("docs".into(), "~/a,b/".into()), ("work".into(), "~/work/".into())]
    );
    assert_eq!(
        endpoints,
        [
            ("box".into(), "http://box:8080/v1".into()),
            ("bare".into(), String::new())
        ]
    );
    assert_eq!(join_pairs(&aliases, true), "docs=~/a,b/\nwork=~/work/");
    assert_eq!(join_pairs(&endpoints, false), "box=http://box:8080/v1, bare=");
}

#[test]
fn a_kind_with_options_or_entries_opens_a_page() {
    let paged = [MESSAGES, SANDBOX, MODELS, ALIASES];
    let inline = [Kind::Text, Kind::Path, Kind::Color, Kind::Key];

    assert!(paged.iter().all(|kind| kind.pages()));
    assert!(inline.iter().all(|kind| !kind.pages()));
    assert!(ALIASES.alias() && ALIASES.pairs());
    assert!(ENDPOINTS.pairs() && !ENDPOINTS.alias());
    assert!(EDITOR.free() && !SANDBOX.free());
}

#[test]
fn options_name_what_each_does() {
    let thoughts = THOUGHTS.options();
    let sandbox = SANDBOX.options();

    assert_eq!(thoughts.len(), 3);
    assert_eq!(thoughts[1], Opt::new("folded", "1 line each, a click opens it"));
    assert!(sandbox.iter().any(|option| option.value == "ssh:" && option.more));
    assert_eq!(Kind::Text.options(), Vec::<Opt>::new());
}

/// A new key without its row in the docs fails here.
#[test]
fn the_docs_name_every_setting() {
    let docs = include_str!("../../../site/src/content/docs/reference/configuration.md");

    for spec in &crate::features::settings::schema::SPECS {
        let row = match spec.key.split_once('.') {
            // the slots of the palette share 1 row
            Some(("colors", slot)) if slot != "scheme" => format!("`{slot}`"),
            Some((table, key)) => format!("| `[{table}] {key}` |"),
            None if spec.key == "aliases" => "| `[aliases]` |".to_string(),
            None => format!("| `{}` |", spec.key),
        };

        assert!(docs.contains(&row), "configuration.md: 0 row {row}");
    }
}
