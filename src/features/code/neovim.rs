//! Questions to a running Neovim, over its server socket.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use super::context::{Known, Place};
use super::editors::vim_string;
use super::keyboard::Keyboard;
use super::remote::evaluate;
use super::turns::Owner;

const ANSWER: Duration = Duration::from_secs(1);
const SAVE: Duration = Duration::from_secs(5);

/// The names of the files with unsaved edits, from the checkout on.
const UNSAVED: &str = "map(filter(getbufinfo({'bufmodified': 1}), {_, buf -> buf.name != '' \
    && getbufvar(buf.bufnr, '&buftype') == ''}), {_, buf -> fnamemodify(buf.name, ':.')})";

/// The place in front of the owner and the files with unsaved edits.
pub(super) fn know(socket: &Path) -> Known {
    // ^V is a char no string of Vim's script can spell in single quotes
    let expression = format!(
        "json_encode({{'file': &buftype == '' ? expand('%:.') : '', 'line': line('.'), 'other': line('v'), \
         'text': mode() =~# \"^[vV\\<C-v>]\" ? join(getregion(getpos('v'), getpos('.'), {{'type': mode()}}), \"\\n\") : '', \
         'visual': mode() =~# \"^[vV\\<C-v>]\", 'unsaved': {UNSAVED}}})"
    );

    evaluate(socket, &expression, ANSWER)
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
        .map_or_else(Known::default, |answer: Value| parse(&answer))
}

fn parse(answer: &Value) -> Known {
    let line = |key: &str| answer[key].as_u64().unwrap_or(1) as u32;
    let visual = answer["visual"].as_u64() == Some(1) || answer["visual"].as_bool() == Some(true);
    let other = if visual { line("other") } else { line("line") };
    let file = answer["file"].as_str().unwrap_or_default();

    let place = (!file.is_empty()).then(|| Place {
        file: file.to_string(),
        first: line("line").min(other),
        last: line("line").max(other),
        text: answer["text"].as_str().unwrap_or_default().to_string(),
    });

    Known {
        place,
        unsaved: names(&answer["unsaved"]),
    }
}

fn names(list: &Value) -> Option<Vec<String>> {
    list.as_array()
        .map(|names| names.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

/// Every file with unsaved edits to the disk; the ones that still have some after it.
pub(super) fn save(socket: &Path) -> Option<Vec<String>> {
    let expression = format!("[execute('silent! wall'), json_encode({UNSAVED})][1]");

    names(&serde_json::from_str(&evaluate(socket, &expression, SAVE).ok()?).ok()?)
}

/// What Neovim says about the locks.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Synced {
    pub owner: Owner,
    /// The files that changed on the disk and have unsaved edits: the text stays.
    pub kept: Vec<String>,
}

/// What Neovim locks, and what it does on the way.
#[derive(Default)]
pub(super) struct Sync<'context> {
    /// Every file the owner can't type into from now on.
    pub locked: &'context [PathBuf],
    /// Locked too, if it is not the owner's now.
    pub claim: Option<&'context Path>,
    /// The cursor in `claim` is 0 reason against it.
    pub yields: bool,
    /// The files that changed on the disk are read again.
    pub check: bool,
}

/// The locks of codehead in the Neovim behind SOCKET (1 step for it: 0 key comes in between);
/// None: 0 answer.
pub(super) fn sync(socket: &Path, sync: &Sync<'_>) -> Option<Synced> {
    let args = json!({
        "locked": sync.locked,
        "claim": sync.claim.unwrap_or(Path::new("")),
        "yields": sync.yields,
        "check": sync.check,
    });
    let lua = include_str!("neovim_locks.lua").replace('\n', " ");

    let expression = format!(
        "json_encode(luaeval({}, json_decode({})))",
        vim_string(&lua),
        vim_string(&args.to_string())
    );

    let answer: Value = serde_json::from_str(&evaluate(socket, &expression, ANSWER).ok()?).ok()?;

    Some(Synced {
        owner: Owner {
            unsaved: answer["unsaved"].as_bool(),
            here: answer["here"].as_bool() == Some(true),
        },
        kept: names(&answer["kept"]).unwrap_or_default(),
    })
}

/// The file the cursor is in.
pub(super) fn current(socket: &Path) -> Option<PathBuf> {
    let name = evaluate(socket, "expand('%:p')", ANSWER).ok()?;

    Some(PathBuf::from(name.trim_end())).filter(|file| !file.as_os_str().is_empty())
}

/// BYTES are text: they land only while the Neovim behind SOCKET takes text.
pub(super) fn type_text(socket: &Path, keyboard: &Keyboard, bytes: Vec<u8>) {
    if evaluate(socket, "mode()", ANSWER).is_ok_and(|mode| mode.starts_with(['i', 'R'])) {
        keyboard.write(bytes);
    }
}

#[cfg(test)]
#[path = "code_neovim_tests.rs"]
mod tests;
