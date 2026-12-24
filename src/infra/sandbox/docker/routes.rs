//! Which Docker API calls a sandbox makes: never the daemon's setup, never a volume prune (the owner's data).

/// What the proxy does with 1 call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// Through as is: 1 request, its reply.
    Pass,
    /// Through as is, then bytes both ways (attach, exec, a build's session).
    Hijack,
    /// Its body checked and rewritten first (`create::container`).
    Create,
    /// Its body checked first (`create::exec`).
    Exec,
    /// A volume: its body checked first (`create::volume`).
    Volume,
    /// New limits of a container: its body checked first (`create::update`).
    Update,
    /// A start of this container: its bind sources checked again (`Guard::unmoved`), 0 body.
    Start(String),
    /// Its query checked first (`create::build`).
    Build,
    Refuse(String),
}

/// The actions on 1 container (`containers/{id}/ACTION`) a sandbox runs.
const CONTAINER_ACTIONS: [&str; 8] = [
    "stop", "kill", "wait", "resize", "pause", "unpause", "rename", "archive",
];

/// The route of METHOD on PATH (0 API version, 0 query).
pub(super) fn route(method: &str, path: &str) -> Route {
    // what the daemon's router decodes or cleans: 0 hidden 2nd path
    if path.contains('%') || path.contains("//") || path.split('/').any(|part| part == "." || part == "..") {
        return Route::Refuse(format!("path {path}"));
    }

    let parts: Vec<&str> = path.split('/').collect();

    match method {
        "GET" | "HEAD" => read(&parts),
        "POST" => post(&parts),
        "PUT" => match parts.as_slice() {
            ["containers", _, "archive"] => Route::Pass,
            _ => refused(method, path),
        },
        "DELETE" => match parts.first() {
            Some(&("containers" | "images" | "volumes" | "networks")) if parts.len() >= 2 => Route::Pass,
            _ => refused(method, path),
        },
        _ => refused(method, path),
    }
}

/// A read: any but the daemon's secrets and configs (swarm).
fn read(parts: &[&str]) -> Route {
    match parts {
        ["containers", _, "attach", "ws"] => Route::Hijack,
        [first, ..] if matches!(*first, "secrets" | "configs") => Route::Refuse(format!("{first}: swarm data")),
        _ => Route::Pass,
    }
}

/// A POST: the calls of `docker run`, `exec`, `build`, `pull`, `push`, `compose`.
fn post(parts: &[&str]) -> Route {
    match parts {
        ["containers", "create"] => Route::Create,
        ["containers", "prune"]
        | ["images", "prune" | "create" | "load"]
        | ["networks", "prune" | "create"]
        | ["networks", _, "connect" | "disconnect"]
        | ["exec", _, "resize"]
        | ["commit" | "auth"]
        | ["build", "prune" | "cancel"] => Route::Pass,
        ["containers", _, "attach"] | ["exec", _, "start"] | ["session" | "grpc"] => Route::Hijack,
        ["build"] => Route::Build,
        ["containers", _, "exec"] => Route::Exec,
        ["containers", _, "update"] => Route::Update,
        ["containers", id, "start" | "restart"] => Route::Start((*id).to_string()),
        ["containers", _, action] if CONTAINER_ACTIONS.contains(action) => Route::Pass,
        ["volumes", "create"] => Route::Volume,
        ["images", .., "tag" | "push"] if parts.len() >= 3 => Route::Pass,
        _ => refused("POST", &parts.join("/")),
    }
}

fn refused(method: &str, path: &str) -> Route {
    Route::Refuse(format!("{method} /{path} is not a call a sandbox makes"))
}
