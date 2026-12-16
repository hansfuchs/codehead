//! The IDE codehead opens: the worktree (menu → IDE) or a file at a line (`e` in the changes / files view).
//! Setting `editor` ($`CODEHEAD_EDITOR)`: `auto` (default: VS Code family, else Cursor, Zed,
//! `JetBrains`, first on PATH or in /Applications), a command name, or a path.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// VS Code, `VSCodium`, Insiders, Cursor, Windsurf: `-g file:line`, the window with the folder.
    VsCode,
    /// Zed: `file:line`.
    Zed,
    /// `IntelliJ` family: `--line N file`.
    JetBrains,
    /// Flow Control (flow-control.dev): its own window (`--gui --project wt file:line`); a
    /// running instance with the worktree as a project gets the file (`--connect`).
    Flow,
    /// Anything else: `file:line`.
    Other,
    /// `terminal`: $VISUAL / $EDITOR full screen in codehead's terminal: `+line file`.
    Terminal,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Editor {
    pub bin: PathBuf,
    pub kind: Kind,
}

/// Kind of the editor command BIN by its file name (`.exe`, `.cmd`: the same).
pub(crate) fn kind_of(bin: &Path) -> Kind {
    let name = bin
        .file_stem()
        .map_or_default(|stem| stem.to_string_lossy().to_lowercase());

    match name.as_str() {
        "code" | "codium" | "vscodium" | "code-oss" | "code-insiders" | "cursor" | "windsurf" | "positron" => {
            Kind::VsCode
        }
        "zed" | "zeditor" | "zed-preview" => Kind::Zed,
        "flow" => Kind::Flow,
        "idea" | "webstorm" | "pycharm" | "goland" | "rustrover" | "clion" | "phpstorm" | "rider" | "rubymine"
        | "datagrip" => Kind::JetBrains,
        _ => Kind::Other,
    }
}

/// The CLI inside a macOS app bundle, in /Applications or ~/Applications.
fn in_apps() -> Option<PathBuf> {
    let home = crate::infra::config::home();
    let bundles = [
        ("Visual Studio Code.app", "Contents/Resources/app/bin/code"),
        ("VSCodium.app", "Contents/Resources/app/bin/codium"),
        (
            "Visual Studio Code - Insiders.app",
            "Contents/Resources/app/bin/code-insiders",
        ),
        ("Cursor.app", "Contents/Resources/app/bin/cursor"),
        ("Zed.app", "Contents/MacOS/cli"),
    ];

    [PathBuf::from("/Applications"), home.join("Applications")]
        .iter()
        .flat_map(|dir| bundles.map(|(app, bin)| dir.join(app).join(bin)))
        .find(|path| path.is_file())
}

/// The editor of the setting; None: 0 found.
pub(crate) fn find() -> Option<Editor> {
    let want = std::env::var("CODEHEAD_EDITOR")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(crate::infra::config::editor)
        .unwrap_or_else(|| "auto".into());

    // $CODEHEAD_VSCODE: the older override
    if want == "auto"
        && let Some(bin) = std::env::var_os("CODEHEAD_VSCODE")
            .map(PathBuf::from)
            .filter(|bin| bin.is_file())
    {
        return Some(Editor {
            kind: Kind::VsCode,
            bin,
        });
    }

    // `terminal`: $VISUAL, else $EDITOR, else nvim / vi (run full screen by the thread view)
    if want == "terminal" {
        let ed = std::env::var("VISUAL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| std::env::var("EDITOR").ok().filter(|value| !value.trim().is_empty()));
        let name = ed
            .as_deref()
            .and_then(|command| command.split_whitespace().next())
            .map(str::to_string)
            .or_else(|| crate::infra::paths::which("nvim").map(|_| "nvim".into()))
            .unwrap_or_else(|| "vi".into());

        return crate::infra::paths::which(&name).map(|bin| Editor {
            bin,
            kind: Kind::Terminal,
        });
    }

    let bin = if want == "auto" {
        [
            "code",
            "codium",
            "code-insiders",
            "cursor",
            "zed",
            "idea",
            "webstorm",
            "pycharm",
            "rustrover",
        ]
        .iter()
        .find_map(|name| crate::infra::paths::which(name))
        .or_else(in_apps)
    } else {
        crate::infra::paths::which(&want)
    }?;

    // the Zed bundle's CLI is called `cli`
    let kind = if bin.ends_with("Contents/MacOS/cli") {
        Kind::Zed
    } else {
        kind_of(&bin)
    };

    Some(Editor { bin, kind })
}

/// Arguments that open FILE (relative to WT) at LINE.
pub(crate) fn args_at(kind: Kind, checkout: &Path, file: &str, line: u32) -> Vec<OsString> {
    let full = checkout.join(file);

    match kind {
        Kind::VsCode => vec![
            checkout.into(),
            "-g".into(),
            format!("{}:{line}", full.display()).into(),
        ],
        Kind::JetBrains => vec!["--line".into(), line.to_string().into(), full.into()],
        Kind::Terminal => vec![format!("+{line}").into(), full.into()],
        // the worktree too: Zed takes the window that has it open, else a new one
        Kind::Zed => vec![checkout.into(), format!("{}:{line}", full.display()).into()],
        Kind::Flow => vec![
            "--gui".into(),
            "--project".into(),
            checkout.into(),
            format!("{}:{line}", full.display()).into(),
        ],
        Kind::Other => vec![format!("{}:{line}", full.display()).into()],
    }
}

impl Kind {
    /// The editor runs full screen in codehead's terminal (codehead suspends meanwhile).
    pub(crate) fn in_terminal(self) -> bool {
        matches!(self, Kind::Terminal)
    }
}

/// Arguments that open the worktree WT: the window that has it open, else a new one.
pub(crate) fn args_dir(kind: Kind, worktree: &Path) -> Vec<OsString> {
    match kind {
        Kind::Flow => vec!["--gui".into(), "--project".into(), worktree.into()],
        _ => vec![worktree.into()],
    }
}

/// Start E with ARGS, detached. Err: why not.
pub(crate) fn spawn(editor: &Editor, args: &[OsString]) -> Result<(), String> {
    std::process::Command::new(&editor.bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("{}: {err}", editor.bin.display()))
}

/// Once per machine, for a worktree under codehead's worktrees dir: how to stop the trust
/// prompt / restricted mode for every worktree at once.
pub(crate) fn trust_hint(checkout: &Path) -> Option<String> {
    let root = crate::engine::data_dir().join("worktrees");
    if !checkout.starts_with(&root) {
        return None;
    }

    let mark = crate::infra::config::home().join(".cache/codehead/trust-hint");
    if mark.exists() {
        return None;
    }

    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    let _ = std::fs::write(&mark, "");

    Some(format!(
        "1 time: trust {} in your editor (its subfolders: every worktree)",
        root.display()
    ))
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;

pub(crate) fn edit_env(path: &Path) {
    let ed = std::env::var("VISUAL")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var("EDITOR").ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| {
            if crate::infra::paths::which("nvim").is_some() {
                "nvim".into()
            } else {
                "vi".into()
            }
        });

    let mut parts = ed.split_whitespace();
    let bin = parts.next().unwrap_or("vi");
    let _ = Command::new(bin).args(parts).arg(path).status();
}
