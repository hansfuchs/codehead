//! Paste for the prompts: a clipboard image, a dropped image path or a long text becomes a file and a marker.

use std::path::{Path, PathBuf};

use crate::infra::clip;

/// Pasted text longer than this (chars) goes in as a file attachment plus a marker.
pub(crate) const PASTE_INLINE_MAX: usize = 1024;
const IMAGE_EXT: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "heic"];

/// Paste of 1 dropped file path: `'/a b.png'`, `/a\ b.png`, `file:///a.png`. None: not 1 existing file.
pub(crate) fn dropped_file(text: &str) -> Option<PathBuf> {
    let trimmed = text.trim();
    if trimmed.contains('\n') {
        return None;
    }

    let path = if let Some(url) = trimmed.strip_prefix("file://") {
        use std::os::unix::ffi::OsStringExt;

        PathBuf::from(std::ffi::OsString::from_vec(crate::infra::sandbox::percent_decode(url)))
    } else {
        let quoted = ['\'', '"']
            .iter()
            .find_map(|&quote| trimmed.strip_prefix(quote)?.strip_suffix(quote));

        PathBuf::from(quoted.map_or_else(|| unescaped(trimmed), String::from))
    };

    (path.is_absolute() && path.is_file()).then_some(path)
}

/// TEXT without its shell escapes: `/a\ \(b\).png`.
fn unescaped(text: &str) -> String {
    let mut chars = text.chars();
    let mut out = String::new();

    while let Some(letter) = chars.next() {
        out.extend(if letter == '\\' { chars.next() } else { Some(letter) });
    }

    out
}

/// A new empty file NAME(n) in DIR, n the 1st free one after USED: another codehead on this thread numbers its own.
fn reserve(dir: &Path, used: usize, name: impl Fn(usize) -> String) -> Option<(usize, PathBuf)> {
    std::fs::create_dir_all(dir).ok()?;

    for number in used + 1.. {
        let file = dir.join(name(number));

        match std::fs::File::create_new(&file) {
            Ok(_) => return Some((number, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }

    None
}

pub(crate) fn is_image(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| IMAGE_EXT.contains(&ext.to_string_lossy().to_lowercase().as_str()))
}

/// Marker for a long paste, like Claude Code: `[Pasted text #1 +12 lines]`.
pub(crate) fn text_marker(number: usize, text: &str) -> String {
    format!("[Pasted text #{number} +{} lines]", text.lines().count())
}

/// What a paste turns into.
#[derive(Debug, PartialEq)]
pub(crate) enum Pasted {
    /// Goes into the input as is.
    Text(String),
    /// A file to attach; MARKER goes into the input.
    File { path: PathBuf, marker: String },
    /// Empty paste, 0 clipboard image, 0 clipboard text.
    Nothing,
}

/// Counters + the dir of the pasted files.
pub(crate) struct Paster {
    pub dir: PathBuf,
    pub images: usize,
    pub texts: usize,
    /// Pasted text goes into the input whole, however long (the prompt of a new thread).
    pub whole: bool,
}

impl Paster {
    /// The counters go on after the files already in DIR: a new paste never overwrites an earlier message's file.
    pub(crate) fn new(dir: PathBuf) -> Paster {
        let mut paster = Paster {
            dir,
            images: 0,
            texts: 0,
            whole: false,
        };

        for entry in std::fs::read_dir(&paster.dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let count = |pre: &str, ext: &str| name.strip_prefix(pre)?.strip_suffix(ext)?.parse::<usize>().ok();

            restore_paste_counters(&mut paster, count);
        }

        paster
    }

    /// Never a `[Pasted text #n]` marker: the text itself.
    pub(crate) fn whole(mut self) -> Paster {
        self.whole = true;
        self
    }

    /// MARKER (`[Image #3]`, `[Pasted text #2 +5 lines]`) is in use: new pastes number after it.
    pub(crate) fn seen(&mut self, marker: &str) {
        let count = |pre: &str| {
            marker
                .strip_prefix(pre)?
                .split([']', ' '])
                .next()?
                .parse::<usize>()
                .ok()
        };

        if let Some(number) = count("[Image #") {
            self.images = self.images.max(number);
        } else if let Some(number) = count("[Pasted text #") {
            self.texts = self.texts.max(number);
        }
    }

    /// A paste event's text. Empty (cmd+v on an image in some terminals): the clipboard image.
    pub(crate) fn paste(&mut self, text: &str) -> Pasted {
        paste_into(self, text)
    }

    /// ctrl+v (Claude Code's image key): the clipboard image, else the clipboard text.
    pub(crate) fn clipboard(&mut self) -> Pasted {
        if let Some(image) = clipboard_image(self) {
            return image;
        }

        match clip::paste() {
            Some(text) if !text.is_empty() => self.paste(&text),
            _ => Pasted::Nothing,
        }
    }
}

fn clipboard_image(paster: &mut Paster) -> Option<Pasted> {
    let (number, file) = reserve(&paster.dir, paster.images, |number| format!("image-{number}.png"))?;

    if !clip::paste_image(&file) {
        let _ = std::fs::remove_file(&file);

        return None;
    }

    paster.images = number;

    Some(Pasted::File {
        path: file,
        marker: format!("[Image #{number}]"),
    })
}

fn restore_paste_counters(paster: &mut Paster, count: impl Fn(&str, &str) -> Option<usize>) {
    if let Some(number) = count("image-", ".png") {
        paster.images = paster.images.max(number);
    } else {
        restore_text_counter(paster, count);
    }
}

fn restore_text_counter(paster: &mut Paster, count: impl Fn(&str, &str) -> Option<usize>) {
    if let Some(number) = count("pasted-text-", ".txt") {
        paster.texts = paster.texts.max(number);
    }
}

#[cfg(test)]
#[path = "prompt_input_attach_tests.rs"]
mod tests;

fn paste_into(paster: &mut Paster, text: &str) -> Pasted {
    if text.is_empty() {
        return paster.clipboard();
    }

    if let Some(file) = dropped_file(text) {
        if is_image(&file) {
            paster.images += 1;
            return Pasted::File {
                path: file,
                marker: format!("[Image #{}]", paster.images),
            };
        }

        return Pasted::Text(file.display().to_string());
    }

    if paster.whole || text.chars().count() <= PASTE_INLINE_MAX || crate::ui::code::looks_code(text) {
        return Pasted::Text(text.to_string());
    }

    // terminals paste line breaks as \r: count and store them as \n
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let name = |number: usize| format!("pasted-text-{number}.txt");
    let Some((number, file)) = reserve(&paster.dir, paster.texts, name) else {
        return Pasted::Text(text);
    };

    if std::fs::write(&file, &text).is_err() {
        let _ = std::fs::remove_file(&file);

        return Pasted::Text(text);
    }

    paster.texts = number;

    Pasted::File {
        marker: text_marker(paster.texts, &text),
        path: file,
    }
}
