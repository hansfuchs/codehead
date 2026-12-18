//! The editors the code tab hosts: how each starts on a checkout (and a file), how a file gets
//! into a running one. 0 config file of theirs is written: each starts with the owner's own, Helix in
//! codehead's colors (`helix_theme`).

use std::path::{Path, PathBuf};

/// How a file reaches a running editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Open {
    /// 0 remote: an untouched session restarts on the file; a touched one keeps its state.
    Restart,
    /// Neovim's server socket (`--listen`): `:edit` through `--remote-expr`.
    Remote,
    /// Helix: 0 remote, so `:open` goes in as keys, once its prompt shows (`typed`).
    Typed,
    /// The owner's command: 0 way to start it on a file, the toast names it.
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Editor {
    /// What the toasts call it.
    pub name: String,
    pub argv: Vec<String>,
    pub open: Open,
    /// Neovim's server socket.
    pub socket: Option<PathBuf>,
}

/// Helix's names: `hx` as upstream builds it, `helix` as Arch packages it.
pub(super) const HELIX: [&str; 2] = ["hx", "helix"];

/// The code tab's editor from the `code_editor` setting, for checkout DIR at TARGET (file, line).
/// Tests: 0 editor, so 0 real program spawns from a view a test builds.
pub(crate) fn configured(dir: &Path, target: Option<(&Path, u32)>) -> Option<Editor> {
    if cfg!(test) {
        return None;
    }

    editor_for(&crate::infra::config::code_editor(), dir, target)
}

/// The code tab's editor for SETTING (`auto`, `off`, `hx`, `nvim`, a command line) on checkout
/// DIR, at TARGET (file, line); None: off, or 0 such program on PATH.
pub(crate) fn editor_for(setting: &str, dir: &Path, target: Option<(&Path, u32)>) -> Option<Editor> {
    match setting {
        "off" => None,
        "auto" | "hx" | "helix" | "nvim" => {
            program(setting, crate::infra::paths::on_path).map(|bin| known(bin, dir, target))
        }
        command => custom(command),
    }
}

/// The program of SETTING this machine HAS; `auto`: Helix, else Neovim.
fn program(setting: &str, has: fn(&str) -> bool) -> Option<&'static str> {
    let names: &[&'static str] = match setting {
        "auto" => &[HELIX[0], HELIX[1], "nvim"],
        "nvim" => &["nvim"],
        _ => &HELIX,
    };

    names.iter().copied().find(|bin| has(bin))
}

fn known(bin: &str, dir: &Path, target: Option<(&Path, u32)>) -> Editor {
    let at = target.map(|(file, line)| format!("{}:{}", file.display(), line.max(1)));

    match bin {
        "nvim" => {
            let socket = socket_path("nvim", dir);
            let mut argv = vec!["nvim".to_string()];

            if let Some(socket) = &socket {
                argv.extend(["--listen".into(), socket.display().to_string()]);
            }

            if let Some((file, line)) = target {
                argv.extend([format!("+{}", line.max(1)), file.display().to_string()]);
            }

            Editor {
                name: "Neovim".into(),
                argv,
                open: if socket.is_some() { Open::Remote } else { Open::Restart },
                socket,
            }
        }
        _ => Editor {
            name: "Helix".into(),
            // 0 file: its file picker on the checkout
            argv: vec![bin.to_string(), at.unwrap_or_else(|| ".".into())],
            open: Open::Typed,
            socket: None,
        },
    }
}

/// A command line of the owner's: its words, as given, `~/` as home (0 file argument: it opens
/// on its own).
// shortcut: split on whitespace, 0 quotes; parse quotes once a command needs a spaced argument.
fn custom(command: &str) -> Option<Editor> {
    let argv: Vec<String> = command
        .split_whitespace()
        .map(|word| match word.strip_prefix("~/") {
            Some(rest) => crate::infra::config::home().join(rest).display().to_string(),
            None => word.to_string(),
        })
        .collect();
    let bin = argv.first()?;
    if !crate::infra::paths::on_path(bin) && !Path::new(bin).is_file() {
        return None;
    }

    Some(Editor {
        name: bin.rsplit('/').next().unwrap_or(bin).to_string(),
        argv,
        open: Open::Manual,
        socket: None,
    })
}

/// The bytes a unix socket's path may have (macOS: 104, Linux: 108).
const SOCKET_PATH_MAX: usize = 104;

/// The socket of editor BIN for DIR: 1 per codehead process and checkout. None: its path is too long.
fn socket_path(bin: &str, dir: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    dir.hash(&mut hasher);

    // the host's own temp dir: an agent's sandbox can't reach the socket and drive the editor
    let name = format!("{bin}-{}-{:x}.sock", std::process::id(), hasher.finish());

    crate::engine::host_temp(&name).ok().filter(|path| fits_a_socket(path))
}

fn fits_a_socket(path: &Path) -> bool {
    path.as_os_str().len() < SOCKET_PATH_MAX
}

/// Why EDITOR takes 0 file while it runs.
pub(crate) fn no_remote(editor: &Editor) -> &'static str {
    match editor.name.as_str() {
        "Neovim" => "0 socket: a temp dir with a long path",
        _ => "it has 0 remote control",
    }
}

/// The argv that opens FILE at LINE in the Neovim behind SOCKET.
pub(crate) fn remote_open(socket: &Path, file: &Path, line: u32) -> Vec<String> {
    let path = file.display().to_string().replace('\'', "''");

    vec![
        "nvim".into(),
        "--server".into(),
        socket.display().to_string(),
        "--remote-expr".into(),
        // a modified buffer under `nohidden` refuses `edit` (E37): a split keeps it
        format!(
            "execute((&modified && !&hidden ? 'split' : 'edit') .. ' +{} ' .. fnameescape('{path}'))",
            line.max(1)
        ),
    ]
}

#[cfg(test)]
#[path = "code_editors_tests.rs"]
mod tests;
