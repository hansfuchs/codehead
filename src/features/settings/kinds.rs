//! What a setting holds, and so how its row edits; the file keeps 1 string per setting, a list joins its entries.

/// An option of a setting: its value in the file, what it does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opt {
    pub(crate) value: String,
    pub(crate) about: String,
    /// The value is a start (`ssh:`, `api:ollama:`): the owner types its end.
    pub(crate) more: bool,
}

impl Opt {
    fn new(value: &str, about: &str) -> Opt {
        Opt {
            value: value.into(),
            about: about.into(),
            more: false,
        }
    }

    fn start(value: &str, about: &str) -> Opt {
        Opt {
            more: true,
            ..Opt::new(value, about)
        }
    }
}

/// The entries of a list setting: what 1 is called, how the file joins them.
#[derive(Clone, Copy)]
pub(crate) struct Entries {
    pub(crate) one: &'static str,
    pub(crate) many: &'static str,
    /// The file joins with `, ` (else with a space).
    pub(crate) comma: bool,
    /// Entries are paths: path suggestions.
    pub(crate) paths: bool,
    /// What holds with 0 entry too ("": nothing).
    pub(crate) always: &'static str,
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Text,
    Path,
    /// `#RRGGBB`, with a swatch.
    Color,
    /// A key of the keyboard: typed, or pressed.
    Key,
    /// 1 of a fixed set (value, what it does): space takes the next.
    Choice(&'static [(&'static str, &'static str)]),
    /// 1 of the options of now (agents, harnesses …); FREE: or a typed value.
    Pick {
        options: fn() -> Vec<Opt>,
        free: bool,
    },
    List(Entries),
    /// Entries as (name, value). ALIAS: the path aliases (their own table), else `name=value` joined with `, `.
    Pairs {
        entries: Entries,
        alias: bool,
    },
}

impl Kind {
    /// Its row opens a page (options, entries), not an input in the row.
    pub(crate) fn pages(self) -> bool {
        matches!(
            self,
            Kind::Choice(_) | Kind::Pick { .. } | Kind::List(_) | Kind::Pairs { .. }
        )
    }

    /// The options of now. Empty: 0 options (a text, a list).
    pub(crate) fn options(self) -> Vec<Opt> {
        match self {
            Kind::Choice(choices) => choices.iter().map(|(value, about)| Opt::new(value, about)).collect(),
            Kind::Pick { options, .. } => options(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn entries(self) -> Option<Entries> {
        match self {
            Kind::List(entries) | Kind::Pairs { entries, .. } => Some(entries),
            _ => None,
        }
    }

    /// A typed value is fine too.
    pub(crate) fn free(self) -> bool {
        matches!(self, Kind::Pick { free: true, .. })
    }

    /// The path aliases.
    pub(crate) fn alias(self) -> bool {
        matches!(self, Kind::Pairs { alias: true, .. })
    }

    pub(crate) fn pairs(self) -> bool {
        matches!(self, Kind::Pairs { .. })
    }
}

/// The entries of list VALUE as the file holds it.
pub(crate) fn split(value: &str, entries: Entries) -> Vec<String> {
    let parts: Vec<&str> = if entries.comma {
        value.split(',').collect()
    } else {
        value.split_whitespace().collect()
    };

    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(String::from)
        .collect()
}

/// What joins the pairs of a value: the aliases (0 file text) a line break, a path has commas.
fn between(alias: bool) -> &'static str {
    if alias { "\n" } else { "," }
}

/// The pairs of `name=value, …`.
pub(crate) fn split_pairs(value: &str, alias: bool) -> Vec<(String, String)> {
    value
        .split(between(alias))
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, target) = pair.split_once('=').unwrap_or((pair, ""));

            (name.trim().to_string(), target.trim().to_string())
        })
        .collect()
}

pub(crate) fn join(parts: &[String], entries: Entries) -> String {
    parts.join(if entries.comma { ", " } else { " " })
}

pub(crate) fn join_pairs(pairs: &[(String, String)], alias: bool) -> String {
    pairs
        .iter()
        .map(|(name, target)| format!("{name}={target}"))
        .collect::<Vec<_>>()
        .join(if alias { "\n" } else { ", " })
}

pub(crate) const MESSAGES: Kind = Kind::Choice(&[
    ("bubbles", "boxes, yours on the right"),
    ("lines", "a name and a bar per message"),
]);
pub(crate) const THOUGHTS: Kind = Kind::Choice(&[
    ("hidden", "0 thoughts in the chat"),
    ("folded", "1 line each, a click opens it"),
    ("open", "every thought in full"),
]);
pub(crate) const EDITS: Kind = Kind::Choice(&[
    ("off", "the agent hears of 0 edits"),
    ("files", "the names of the files you changed"),
    ("diff", "the diff of your changes"),
]);
pub(crate) const LEAN_CODE: Kind = Kind::Choice(&[
    ("off", "0 code rules in the prompt"),
    ("lite", "builds what was asked, names the smaller option"),
    ("full", "the smallest complete change"),
    ("ultra", "also pushes back on parts of the request"),
]);
pub(crate) const DENSITY: Kind = Kind::Choice(&[
    ("off", "0 check"),
    ("note", "tells the agent at its next turn"),
    ("fix", "inserts the blank lines after its turn"),
]);
pub(crate) const COMMENTS: Kind = Kind::Choice(&[
    ("off", "0 check"),
    ("note", "asks the agent at its next turn to shorten them"),
]);
pub(crate) const PORTS: Kind = Kind::Choice(&[
    ("auto", "portless when it is installed"),
    ("portless", "always portless"),
    ("block", "$CODEHEAD_PORT only"),
]);
pub(crate) const PREVIEWS: Kind = Kind::Choice(&[
    ("auto", "Ghostty, kitty, Rio, iTerm2, WezTerm, sixel terminals"),
    ("kitty", "the kitty graphics protocol"),
    ("iterm2", "the iTerm2 image protocol"),
    ("sixel", "sixel"),
    ("off", "0 images"),
]);
pub(crate) const MOTION: Kind = Kind::Choice(&[
    ("on", ""),
    ("off", "0 animations: avatars, waves and spinners hold still"),
]);
pub(crate) const NETWORK: Kind = Kind::Choice(&[
    ("on", "every host"),
    ("allow", "only the allowed hosts, through codehead's proxy"),
]);
pub(crate) const ACCESS: Kind = Kind::Choice(&[
    ("open", "read + write everywhere · secrets hidden"),
    ("read", "read everywhere · write in the thread's repos"),
    ("private", "only the thread's repos · other repos hidden"),
]);
pub(crate) const SCHEME: Kind = Kind::Choice(&[
    ("ember", "orange on a dark brown"),
    ("lavender", "violet"),
    ("coral", "red"),
    ("amber", "yellow"),
    ("paper", "light: ink on warm paper"),
]);
pub(crate) const TERMINALS: Kind = Kind::Choice(&[
    ("right", "a column beside the editor"),
    ("bottom", "under it, full width: long lines stay whole"),
]);
pub(crate) const EFFORT: Kind = Kind::Choice(&[("low", ""), ("medium", ""), ("high", ""), ("xhigh", ""), ("max", "")]);
pub(crate) const SANDBOX: Kind = Kind::Pick {
    options: sandboxes,
    free: false,
};
pub(crate) const EDITOR: Kind = Kind::Pick {
    options: editors,
    free: true,
};
pub(crate) const CODE_EDITOR: Kind = Kind::Pick {
    options: code_editors,
    free: true,
};
pub(crate) const RUNNER: Kind = Kind::Pick {
    options: runners,
    free: true,
};

pub(crate) const fn list(one: &'static str, many: &'static str, always: &'static str) -> Kind {
    Kind::List(Entries {
        one,
        many,
        comma: false,
        paths: false,
        always,
    })
}

pub(crate) const fn path_list(always: &'static str) -> Kind {
    Kind::List(Entries {
        one: "path",
        many: "paths",
        comma: false,
        paths: true,
        always,
    })
}

pub(crate) const MODELS: Kind = Kind::List(Entries {
    one: "model",
    many: "models",
    comma: true,
    paths: false,
    always: "",
});
pub(crate) const ENDPOINTS: Kind = Kind::Pairs {
    entries: Entries {
        one: "endpoint",
        many: "endpoints",
        comma: true,
        paths: false,
        always: "ollama, lmstudio, vllm, llamacpp",
    },
    alias: false,
};
pub(crate) const ALIASES: Kind = Kind::Pairs {
    entries: Entries {
        one: "alias",
        many: "aliases",
        comma: false,
        paths: true,
        always: "",
    },
    alias: true,
};

fn sandboxes() -> Vec<Opt> {
    vec![
        Opt::new("os", "every harness in bubblewrap / Seatbelt"),
        Opt::new("container", "Docker / Podman"),
        Opt::start("ssh:", "the thread's host on another box: its ssh host"),
        Opt::start("provider:", "a box from ~/.config/codehead/providers/<name>"),
        Opt::new("off", "0 sandbox"),
    ]
}

fn agents() -> Vec<Opt> {
    crate::domain::agents::cached()
        .iter()
        .map(|agent| Opt::new(&agent.name, &agent.harness_model()))
        .collect()
}

fn editors() -> Vec<Opt> {
    let mut options = vec![Opt::new("auto", "the IDE found on this machine")];

    options.extend(
        ["code", "codium", "cursor", "zed", "idea"]
            .iter()
            .map(|name| Opt::new(name, "")),
    );
    options.push(Opt::new("terminal", "$EDITOR in the terminal"));
    options
}

fn code_editors() -> Vec<Opt> {
    [
        ("auto", "hx, else nvim"),
        ("hx", "Helix"),
        ("nvim", "Neovim"),
        ("off", "the code tab is the chat"),
    ]
    .iter()
    .map(|(name, about)| Opt::new(name, about))
    .collect()
}

/// Who runs a side job: off, a harness (+ its model), a server (+ its model), an agent.
fn runners() -> Vec<Opt> {
    let mut options = vec![Opt::new("off", "never runs")];

    options.extend(super::harness_tab::shown().iter().map(|harness| {
        Opt::start(
            &format!("{}:", harness.name),
            &format!("{} · then its model (empty: its cheapest)", harness.label),
        )
    }));

    options.extend(crate::engine::endpoints::all().iter().map(|endpoint| {
        Opt::start(
            &format!("api:{}:", endpoint.name),
            &format!("{} · then its model", endpoint.url),
        )
    }));

    options.extend(
        agents()
            .into_iter()
            .map(|agent| Opt::new(&agent.value, "an agent: its harness, its cheapest model")),
    );

    options
}

#[cfg(test)]
#[path = "settings_kinds_tests.rs"]
mod tests;
