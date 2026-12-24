use super::{Target, link_target};

#[test]
fn a_file_link_is_copied_and_a_web_link_opens() {
    let here = std::env::current_dir().unwrap();
    let copied = |link: String| match link_target(link) {
        Target::Copy(text) => text,
        _ => String::new(),
    };

    assert_eq!(
        copied(format!("file://{}/src/main.rs#L12", here.display())),
        "src/main.rs:12"
    );
    assert_eq!(copied("file:///etc/hosts".into()), "/etc/hosts");
    assert!(matches!(link_target("https://x.dev".into()), Target::Link(_)));
}
