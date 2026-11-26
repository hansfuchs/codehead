//! The setting of a side job: `off`, empty (the default), `<harness>`, `<harness>:<model>`,
//! `api:<endpoint>:<model>`, or an agent's name (its harness, cheapest model).

/// OpenAI-compatible servers by name: `api:ollama:qwen3-coder` instead of the URL.
pub(crate) const PRESETS: [(&str, &str); 4] = [
    ("ollama", "http://localhost:11434/v1"),
    ("lmstudio", "http://localhost:1234/v1"),
    ("vllm", "http://localhost:8000/v1"),
    ("llamacpp", "http://localhost:8080/v1"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spec {
    Off,
    /// Unset: the default agent's harness, its cheapest model.
    Default,
    Harness {
        name: String,
        model: Option<String>,
    },
    /// An OpenAI-compatible server: ENDPOINT is the base URL (`…/v1`).
    Api {
        endpoint: String,
        model: String,
    },
    Agent(String),
}

/// The spec of setting TEXT: Err(why) for a value 0 runner can take.
pub(crate) fn parse(text: &str) -> Result<Spec, String> {
    let trimmed = text.trim();

    if trimmed.is_empty() {
        return Ok(Spec::Default);
    }

    if trimmed == "off" {
        return Ok(Spec::Off);
    }

    if let Some(rest) = trimmed.strip_prefix("api:") {
        return api(rest);
    }

    let (name, model) = trimmed
        .split_once(':')
        .map_or((trimmed, None), |(name, model)| (name, Some(model.trim())));

    if crate::engine::harnesses::get(name).is_some() {
        return match model {
            Some("") => Err(format!("{trimmed}: model after `{name}:` missing")),
            model => Ok(Spec::Harness {
                name: name.to_string(),
                model: model.map(String::from),
            }),
        };
    }

    if model.is_none() && crate::engine::roster::valid_name(trimmed) {
        return Ok(Spec::Agent(trimmed.to_string()));
    }

    Err(format!(
        "{trimmed}: off, <harness>[:<model>], api:<endpoint>:<model> or an agent's name"
    ))
}

/// `<preset>:<model>` or `<url with path>:<model>`; the model keeps its own `:` and `/`.
fn api(rest: &str) -> Result<Spec, String> {
    let usage =
        "api:<endpoint>:<model>, endpoint: ollama, lmstudio, vllm, llamacpp or a URL with a path (http://host:port/v1)";

    let (endpoint, model) = if let Some(scheme) = rest.find("://") {
        let authority = scheme + 3;
        let path = rest[authority..].find('/').map(|at| authority + at).ok_or(usage)?;
        let end = rest[path..].find(':').map(|at| path + at).ok_or(usage)?;

        (rest[..end].trim_end_matches('/').to_string(), &rest[end + 1..])
    } else {
        let (name, model) = rest.split_once(':').ok_or(usage)?;
        let url = PRESETS
            .iter()
            .find(|(preset, _)| *preset == name)
            .map(|(_, url)| (*url).to_string())
            .ok_or(usage)?;

        (url, model)
    };

    if model.trim().is_empty() {
        return Err(usage.into());
    }

    Ok(Spec::Api {
        endpoint,
        model: model.trim().to_string(),
    })
}
