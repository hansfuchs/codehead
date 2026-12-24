//! Markdown preview: glow output rendered off the UI thread, cached per (file, width, mtime, theme).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use ratatui::text::Line;

use crate::ui::ansi;

/// The file, the width, its time, on a light background.
type Key = (PathBuf, u16, SystemTime, bool);

pub(crate) struct Previews {
    cache: HashMap<Key, Vec<Line<'static>>>,
    pending: Option<Key>,
    tx: Sender<Key>,
    rx: Receiver<(Key, String)>,
}

/// Max. bytes of a file a preview reads: a 2 GB log never fills the memory.
pub(crate) const SHOWN_MAX: u64 = 2 * 1024 * 1024;

/// Max. renders kept: 1 per file (its newest), this many files.
const CACHED_MAX: usize = 64;

/// The first `SHOWN_MAX` bytes of PATH, a regular file only: a FIFO or `/dev/zero` would block or fill the memory.
pub(crate) fn read_shown(path: &std::path::Path) -> Result<String, String> {
    use std::fmt::Write;
    use std::io::Read;

    let meta = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if !meta.is_file() {
        return Err(format!("{}: not a regular file", path.display()));
    }

    let mut bytes = Vec::new();

    std::fs::File::open(path)
        .and_then(|file| file.take(SHOWN_MAX).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;

    let mut text = String::from_utf8_lossy(&bytes).into_owned();

    if meta.len() > SHOWN_MAX {
        let _ = write!(
            text,
            "
… {} MB more, not shown",
            (meta.len() - SHOWN_MAX) / (1024 * 1024)
        );
    }

    Ok(text)
}

fn render(path: &std::path::Path, width: u16, light: bool) -> String {
    let text = match read_shown(path) {
        Ok(text) => text,
        Err(why) => return why,
    };

    let mut glow = Command::new("glow");

    let style = if light { "light" } else { "dark" };

    glow.args(["-s", style, "-w", &width.to_string(), "-"])
        .env("CLICOLOR_FORCE", "1");

    // the text on stdin (the size cap holds); a hung glow ends after 10 s
    match crate::infra::process::run(glow, Some(text.as_bytes()), std::time::Duration::from_secs(10)) {
        Ok(output) if output.success() && !output.stdout.is_empty() => {
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
        _ => text,
    }
}

impl Previews {
    pub(crate) fn new() -> Previews {
        initialize_previews()
    }

    /// Lines for PATH at WIDTH, or None while rendering.
    pub(crate) fn get(&mut self, path: PathBuf, width: u16) -> Option<&Vec<Line<'static>>> {
        let mtime = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let key = (path, width, mtime, crate::ui::theme::pal().light());

        if !self.cache.contains_key(&key) && self.pending.as_ref() != Some(&key) {
            self.pending = Some(key.clone());
            let _ = self.tx.send(key.clone());
        }

        // A changed file or terminal width must not blank the last rendered content.
        self.cache.get(&key).or_else(|| {
            self.cache
                .iter()
                .filter(|((cached_path, ..), _)| *cached_path == key.0)
                .max_by_key(|((_, cached_width, cached_mtime, _), _)| (*cached_width == width, *cached_mtime))
                .map(|(_, lines)| lines)
        })
    }

    /// Collect finished renders. true = something new to draw.
    pub(crate) fn poll(&mut self) -> bool {
        poll_previews(self)
    }
}

fn initialize_previews() -> Previews {
    let (tx, job_rx) = channel::<Key>();
    let (done_tx, rx) = crate::infra::bus::channel();

    std::thread::spawn(move || {
        read_previews(&(job_rx), &(done_tx));
    });

    Previews {
        cache: HashMap::new(),
        pending: None,
        tx,
        rx,
    }
}

fn read_previews(job_rx: &Receiver<Key>, done_tx: &crate::infra::bus::Tx<(Key, String)>) {
    while let Ok(mut key) = job_rx.recv() {
        // only the newest request matters (fast scrolling)
        while let Ok(newer) = job_rx.try_recv() {
            key = newer;
        }

        let out = render(&key.0, key.1, key.3);
        if done_tx.send((key, out)).is_err() {
            break;
        }
    }
}

fn poll_previews(previews: &mut Previews) -> bool {
    let mut any = false;

    while let Ok((key, out)) = previews.rx.try_recv() {
        if previews.pending.as_ref() == Some(&key) {
            previews.pending = None;
        }

        // 1 render per file, `CACHED_MAX` files: a file an agent rewrites each second never grows the cache
        previews.cache.retain(|cached, _| cached.0 != key.0);

        if previews.cache.len() >= CACHED_MAX
            && let Some(oldest) = previews.cache.keys().min_by_key(|cached| cached.2).cloned()
        {
            previews.cache.remove(&oldest);
        }

        previews.cache.insert(key, ansi::to_lines(&out));
        any = true;
    }

    any
}
