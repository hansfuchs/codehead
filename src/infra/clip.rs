//! System clipboard through the usual CLI tools (Wayland first).

use std::io::Write;
use std::process::{Command, Stdio};

fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// The copy tools, in order: (binary, args). Wayland first.
const TOOLS: [(&str, &[&str]); 4] = [
    ("wl-copy", &[]),
    ("xclip", &["-selection", "clipboard"]),
    ("xsel", &["-ib"]),
    ("pbcopy", &[]),
];

/// Copy TEXT. false = 0 clipboard tools found. The tool runs off the UI thread (a spawn and its
/// wait: 5-15 ms); the text is in the clipboard a few ms after the return.
pub(crate) fn copy(text: &str) -> bool {
    // tests: 0 writes to the owner's clipboard; the text for asserts
    #[cfg(test)]
    {
        LAST.with_borrow_mut(|last| *last = text.to_string());
        true
    }

    #[cfg(not(test))]
    copy_with(&TOOLS, text, false)
}

/// `copy` that waits for the tool: the process ends right after (`codehead -c`). false = 0 tool,
/// or it failed.
pub(crate) fn copy_wait(text: &str) -> bool {
    copy_with(&TOOLS, text, true)
}

#[cfg(test)]
thread_local! {
    /// The text the last `copy` of this test thread got.
    pub static LAST: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// TEXT to the 1st of TOOLS on $PATH. WAIT: the tool's end (its exit status), else off the
/// calling thread (true: a tool runs). false = 0 tool.
pub(crate) fn copy_with(tools: &[(&str, &[&str])], text: &str, wait: bool) -> bool {
    let Some((bin, args)) = tools
        .iter()
        .find(|(bin, _)| crate::infra::paths::which(bin).is_some() && (*bin != "wl-copy" || wayland()))
    else {
        return false;
    };

    let (bin, args, text) = (
        bin.to_string(),
        args.iter().map(std::string::ToString::to_string).collect::<Vec<_>>(),
        text.to_string(),
    );

    let run = move || {
        let Ok(mut child) = Command::new(&bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }

        child.wait().is_ok_and(|status| status.success())
    };

    if wait {
        return run();
    }

    std::thread::spawn(run);

    true
}

pub(crate) fn paste() -> Option<String> {
    let tools: [(&str, &[&str]); 4] = [
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-selection", "clipboard", "-o"]),
        ("xsel", &["-ob"]),
        ("pbpaste", &[]),
    ];

    first_output(&tools, |_| true).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Clipboard image → PNG file at DEST. false: 0 image in the clipboard (or 0 tools).
/// macOS: osascript (`PNGf`). Wayland: wl-paste. X11: xclip.
pub(crate) fn paste_image(dest: &std::path::Path) -> bool {
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    let png = |bytes: &[u8]| bytes.starts_with(b"\x89PNG");

    if crate::infra::paths::which("osascript").is_some() {
        let dest_text = dest.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "try\nset d to (the clipboard as «class PNGf»)\non error\nreturn \"none\"\nend try\n\
             set f to open for access POSIX file \"{dest_text}\" with write permission\nset eof f to 0\nwrite d to f\nclose access f\nreturn \"ok\""
        );
        let ok = Command::new("osascript")
            .args(["-e", &script])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();

        if ok.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "ok") {
            return std::fs::read(dest).is_ok_and(|bytes| png(&bytes));
        }

        return false;
    }

    let tools: [(&str, &[&str]); 2] = [
        ("wl-paste", &["--type", "image/png"]),
        ("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"]),
    ];

    first_output(&tools, png).is_some_and(|bytes| std::fs::write(dest, bytes).is_ok())
}

/// The stdout of the 1st of TOOLS (program, args) here that passes and that ACCEPT takes.
fn first_output(tools: &[(&str, &[&str])], accept: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    tools
        .iter()
        .filter(|(bin, _)| crate::infra::paths::on_path(bin) && (*bin != "wl-paste" || wayland()))
        .filter_map(|(bin, args)| {
            Command::new(bin)
                .args(*args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
        })
        .find(|output| output.status.success() && accept(&output.stdout))
        .map(|output| output.stdout)
}
