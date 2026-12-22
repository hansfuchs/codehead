use super::*;

const URL: &str = "https://claude.ai/artifact/5fzzoTzRGmh3jFnK72JgBg";

/// A result as Claude Code logs it: the JSON, then a sentence for the agent.
fn result(title: &str) -> String {
    format!(
        "{{\"contract\":\"0.0.0\",\"read\":\"owner\",\"seq\":2,\"slug\":\"s1\",\"title\":\"{title}\",\"url\":\"{URL}\",\"version\":\"1797627763-6934\"}}\nWhen you tell the user, say you created or updated the artifact."
    )
}

fn event(ts: u64, kind: Kind) -> Event {
    Event {
        ts,
        ..Event::new(Some("ada"), kind)
    }
}

fn call(ts: u64, tool: &str, ok: bool, output: &str) -> [Event; 2] {
    [
        event(
            ts,
            Kind::Tool {
                id: "1".into(),
                name: format!("mcp__claude-artifacts__{tool}"),
                input: serde_json::json!({}),
            },
        ),
        event(
            ts,
            Kind::ToolResult {
                id: "1".into(),
                ok,
                output: output.into(),
            },
        ),
    ]
}

fn says(ts: u64, text: &str) -> Event {
    event(ts, Kind::Text { text: text.into() })
}

fn pages(events: impl IntoIterator<Item = Event>) -> Vec<Page> {
    let mut pages = Pages::default();

    for event in events {
        pages.read(&event);
    }

    pages.found
}

#[test]
fn a_publish_makes_a_page_and_a_republish_keeps_1_with_the_new_time() {
    let found = pages(
        [
            call(1_000, "publish_files", true, &result("Draft")),
            call(5_000, "publish_files", true, &result("Plan")),
            call(9_000, "edit_version", true, &result("Plan")),
        ]
        .into_iter()
        .flatten(),
    );

    assert_eq!(
        found,
        [Page {
            url: URL.into(),
            title: "Plan".into(),
            agent: "ada".into(),
            at: 9,
            readers: "only you",
            made: true,
        }]
    );
}

#[test]
fn a_failed_publish_and_a_read_make_0_pages() {
    let events = [
        call(1_000, "publish_files", false, &result("x")),
        call(1_000, "publish_files", true, "{\"slug\":\"no url\"}"),
        call(1_000, "publish_files", true, "not json"),
        call(1_000, "get_artifact", true, &result("x")),
        call(1_000, "read_artifact", true, &result("x")),
    ];

    assert_eq!(pages(events.into_iter().flatten()), []);
}

#[test]
fn a_link_is_a_linked_page_until_a_publish_makes_it() {
    let link = says(2_000, &format!("See [the **plan**]({URL}?sk=secret)."));
    let found = pages([link.clone()]);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].url, URL, "0 share key");
    assert!(!found[0].made);

    let made = call(3_000, "publish_files", true, &result("Plan"));
    let later = says(8_000, &format!("[artifact]({URL})"));
    let found = pages([link].into_iter().chain(made).chain([later]));

    assert_eq!(found.len(), 1);
    assert!(found[0].made);
    assert_eq!((found[0].title.as_str(), found[0].at), ("Plan", 3));
}

#[test]
fn a_later_link_without_a_title_keeps_the_title() {
    let found = pages([
        says(1_000, "[Shop](https://shop.grok.me/cart)"),
        says(4_000, "**https://shop.grok.me/cart**, done"),
    ]);

    assert_eq!(found.len(), 1);
    assert_eq!((found[0].title.as_str(), found[0].at), ("Shop", 4));
}

#[test]
fn two_spellings_of_a_link_are_1_page() {
    let found = pages([
        says(1_000, "https://shop.chatgpt.site"),
        says(2_000, "https://Shop.chatgpt.site/"),
        says(3_000, "https://Shop.grok.me/Cart"),
        says(4_000, "https://shop.grok.me/Cart"),
    ]);

    let urls: Vec<&str> = found.iter().map(|page| page.url.as_str()).collect();

    assert_eq!(urls, ["https://shop.chatgpt.site", "https://shop.grok.me/Cart"]);
}

#[test]
fn only_what_an_agent_writes_to_the_owner_counts() {
    let prompt = |from: &str| {
        event(
            1_000,
            Kind::Prompt {
                from: from.into(),
                to: vec!["ada".into()],
                text: URL.into(),
            },
        )
    };

    let sequence = event(
        1_000,
        Kind::Sequence {
            op: "step".into(),
            text: URL.into(),
        },
    );

    assert_eq!(pages([prompt("owner"), prompt("bob"), sequence]), []);
}

#[test]
fn the_hosts_of_harness_pages_and_0_look_alikes() {
    for url in [
        "https://shop.chatgpt.site",
        "https://shop.grok.me/a?b=1#c",
        "https://pages.grok.bot/abc",
        "https://3000-x.preview.devinapps.com",
        "https://claude.ai/code/artifact/abcdefgh",
    ] {
        let found = pages([says(1_000, &format!("open {url}."))]);

        assert_eq!(found.len(), 1, "{url}");
        assert_eq!(found[0].url, url);
    }

    for url in [
        "https://claude.ai.example.com/artifact/abcdefgh",
        "https://evil.example/?next=https://claude.ai/artifact/abcdefgh",
        "http://evil.example/?next=https://claude.ai/artifact/abcdefgh",
        "https://evil.example\\@shop.grok.me/",
        "https://notgrok.me",
        "https://shop.grok.me.example.com",
        "https://grok.me",
        "https://pages.grok.bot/",
        "http://shop.grok.me",
        "https://claude.ai/new",
    ] {
        assert_eq!(pages([says(1_000, &format!("open {url}"))]), [], "{url}");
    }
}
