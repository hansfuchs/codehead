//! A published page, from what the publish tool answers.

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Page {
    pub slug: String,
    pub title: String,
    pub url: String,
    /// Its version, counted from 1; 0: unknown.
    pub version: u64,
    /// Who can open it, in words.
    pub readers: &'static str,
}

/// The page OUTPUT tells about. None: it says nothing of one.
pub(crate) fn page(output: &str) -> Option<Page> {
    let from = output.find('{')?;
    let value: Value = serde_json::Deserializer::from_str(&output[from..])
        .into_iter()
        .next()?
        .ok()?;
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();

    let page = Page {
        slug: text("slug"),
        title: text("title"),
        url: text("url"),
        version: value["seq"].as_u64().unwrap_or(0),
        readers: match value["read"].as_str() {
            Some("owner") => "only you",
            Some("users") => "people you chose",
            Some("org") => "your organization",
            Some("public") => "anyone with the link",
            _ => "",
        },
    };

    (!page.slug.is_empty()).then_some(page)
}

#[cfg(test)]
#[path = "outcome_page_tests.rs"]
mod tests;
