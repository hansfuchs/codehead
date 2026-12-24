//! Questions to a running Helix: codehead presses its own keys and reads the answer off Helix's screen.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::context::{Known, Place};
use super::helix_theme::selection_path;
use super::keyboard::{Keyboard, bottom_row, row_text};
use super::locks::Stale;
use super::private_keys::{END, MARK, Private};
use super::turns::Owner;

/// How long Helix may take for 1 answer.
pub(super) const ANSWER: Duration = Duration::from_millis(400);
/// How long a save may take (a formatter runs first).
const SAVE: Duration = Duration::from_secs(5);
/// The columns at the right of Helix's bottom row that show half typed keys and a macro.
const PENDING: usize = 15;

/// Where the cursor is.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Here {
    /// `n`, `s`, `i`.
    pub mode: char,
    pub line: u32,
    /// None: Helix cut the name.
    pub file: Option<String>,
    /// The name as far as it shows.
    shown: String,
}

impl Here {
    /// The cursor can be in FILE (a path from the checkout on).
    pub(super) fn is_in(&self, file: &Path) -> bool {
        match &self.file {
            Some(name) => same_file(name, file),
            None => same_file(&format!("{}…", self.shown), file),
        }
    }
}

impl Keyboard {
    /// What follows PRIVATE's mark in Helix's answer. None: a list, a prompt or half typed keys are in the way.
    fn ask(&self, private: Private, limit: Duration) -> Option<String> {
        let mark = private.mark();

        self.wait(limit, |term| idle(term).then_some(()))?;
        self.keep_bottom();
        self.press(private.key());

        self.wait(limit, |term| answer(term, &mark))
    }

    /// Where the cursor is; None: 0 answer within LIMIT.
    pub(super) fn here(&self, limit: Duration) -> Option<Here> {
        let odd = self.odd.fetch_xor(true, Ordering::Relaxed);

        parse_here(&self.ask(if odd { Private::FileOdd } else { Private::FileEven }, limit)?)
    }

    /// 0 command is half typed, as far as Helix shows it.
    pub(super) fn idle(&self) -> bool {
        idle(&self.term.lock())
    }

    /// A prompt or a list has the keys: they reach 0 file.
    pub(super) fn prompts(&self) -> bool {
        prompts(&self.term.lock())
    }

    /// Whether FILE (from the checkout on) is the owner's now.
    pub(super) fn owner(&self, file: &Path) -> Owner {
        let known = self.veiled(|| self.here(ANSWER).map(|here| (here, self.unsaved())));

        known.map_or_else(Owner::default, |(here, unsaved)| Owner {
            unsaved: unsaved.map(|files| files.iter().any(|open| same_file(open, file))),
            here: here.is_in(file),
        })
    }

    /// The place in front of the owner and the files with unsaved edits.
    pub(super) fn know(&self) -> Known {
        // first the place: its answer proves that 0 list or prompt takes the next keys
        self.veiled(|| self.place().map(|place| (place, self.unsaved())))
            .map_or_else(Known::default, |(place, unsaved)| Known {
                place: Some(place).filter(|place| !place.file.is_empty()),
                unsaved,
            })
    }

    /// None: 0 answer. A buffer without a file: a place without one.
    fn place(&self) -> Option<Place> {
        let selection = selection_path();
        let _ = std::fs::remove_file(&selection);
        let here = parse_here(&self.ask(Private::Place, ANSWER)?)?;
        let other: u32 = self.ask(Private::OtherEnd, ANSWER)?.trim().parse().ok()?;
        let text = std::fs::read_to_string(&selection).unwrap_or_default();
        let _ = std::fs::remove_file(&selection);

        let file = here.file.filter(|file| !file.starts_with('[')).unwrap_or_default();

        // every motion selects in Helix: a word it jumped over is 0 selection of the owner's
        let chosen = here.mode == 's' || text.contains('\n') && text.len() > 1;

        let other = if chosen { other } else { here.line };

        Some(Place {
            file,
            first: here.line.min(other),
            last: here.line.max(other),
            text: if chosen { text } else { String::new() },
        })
    }

    /// The files with unsaved edits; None: 0 answer.
    fn unsaved(&self) -> Option<Vec<String>> {
        let files = self.buffers("%flags +")?;

        // a scratch buffer is 0 file: nothing on the disk waits for it
        Some(files.into_iter().filter(|file| !file.starts_with("[scratch")).collect())
    }

    /// The open files Helix lists for FILTER; None: 0 answer, or not all of them.
    fn buffers(&self, filter: &str) -> Option<Vec<String>> {
        self.press(Private::Buffers.key());
        self.wait(ANSWER, |term| list(term, "").map(drop))?;
        self.write(filter.as_bytes().to_vec());

        let rows = self.every_row(filter);

        self.press(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        self.wait(ANSWER, |term| list(term, filter).is_none().then_some(()))?;

        Some(rows?.into_iter().map(|row| row.file).collect())
    }

    /// The rows of Helix's list for FILTER, page by page; None: it did not show as many as it counts.
    fn every_row(&self, filter: &str) -> Option<Vec<Row>> {
        let Page { count, mut rows } = self.page(filter, &[])?;

        while rows.len() < count {
            self.press(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));

            let next = self.page(filter, &rows)?.rows;
            let new: Vec<Row> = next.into_iter().filter(|row| !rows.contains(row)).collect();

            rows.extend(new);
        }

        Some(rows)
    }

    /// The page of Helix's list for FILTER that shows a row beside the SEEN ones.
    fn page(&self, filter: &str, seen: &[Row]) -> Option<Page> {
        // the list filters off Helix's own thread: 2 equal looks in a row
        let mut last = None;

        self.wait(ANSWER, |term| {
            let page = list(term, filter);
            let settled = page.is_some() && page == last;

            last.clone_from(&page);
            page.filter(|page| settled && (seen.is_empty() || page.rows.iter().any(|row| !seen.contains(row))))
        })
    }

    /// Every file with unsaved edits to the disk; the ones that still have some after it.
    pub(super) fn save(&self) -> Option<Vec<String>> {
        self.veiled(|| self.save_now())
    }

    fn save_now(&self) -> Option<Vec<String>> {
        self.place()?;
        self.press(Private::Save.key());

        let started = std::time::Instant::now();
        let mut left = self.unsaved()?;

        while !left.is_empty() && started.elapsed() < SAVE {
            std::thread::sleep(Duration::from_millis(50));
            left = self.unsaved()?;
        }

        Some(left)
    }

    /// Reloads STALE from the disk; returns the files that stay for their unsaved edits. None: Helix can't now.
    pub(super) fn reload(&self, stale: &[Stale]) -> Option<Vec<PathBuf>> {
        // in the middle of other work: 0 flash of codehead's lists for a later
        let here = self.here(ANSWER)?;
        let reachable = |stale: &Stale| here.mode == 'n' || self.name(&stale.file).is_some_and(|name| here.is_in(name));
        if !stale.iter().all(reachable) {
            return None;
        }

        self.veiled(|| self.reload_now(stale, &here))
    }

    /// FILE from the checkout on.
    fn name<'path>(&self, file: &'path Path) -> Option<&'path Path> {
        file.strip_prefix(&self.root)
            .ok()
            .filter(|name| !name.as_os_str().is_empty())
    }

    fn reload_now(&self, stale: &[Stale], here: &Here) -> Option<Vec<PathBuf>> {
        let unsaved = self.unsaved()?;
        let open = self.buffers("")?;
        let is_open = |name: &Path, files: &[String]| files.iter().any(|shown| same_file(shown, name));
        let named = |stale: &Stale| self.name(&stale.file).map(Path::to_path_buf);

        let (kept, read): (Vec<PathBuf>, Vec<PathBuf>) = stale
            .iter()
            .filter_map(named)
            .filter(|name| is_open(name, &open))
            .partition(|name| is_open(name, &unsaved));

        let swept = stale
            .iter()
            .filter_map(|stale| stale.since)
            .flat_map(|since| {
                open.iter()
                    .flat_map(move |shown| changed_files(&self.root, shown, since))
            })
            .filter(|name| !is_open(name, &unsaved) && !read.contains(name));

        for name in read.iter().cloned().chain(swept) {
            self.read_again(&name, here)?;
        }

        // its answer proves that Helix drew what came before
        self.here(ANSWER);
        self.mark_read();

        Some(kept)
    }

    fn read_again(&self, name: &Path, here: &Here) -> Option<()> {
        if here.is_in(name) {
            self.press(Private::Reload.key());
            return Some(());
        }

        // in insert mode a 2nd view would leave it
        if here.mode != 'n' {
            return None;
        }

        // 0 other way to a file behind: a 2nd view of it, closed again
        let path = super::typed::quoted(name).ok()?;

        self.press(Private::Command.key());
        self.fill_prompt(&format!("vsplit '{path}'")).ok()?;
        self.wait(ANSWER, |term| (!bottom_row(term).starts_with(':')).then_some(()))?;
        self.press(Private::Reload.key());
        self.press(Private::CloseView.key());

        Some(())
    }
}

/// The files under ROOT that SHOWN, a name off Helix's list, can be and that changed since SINCE.
fn changed_files(root: &Path, shown: &str, since: SystemTime) -> Vec<PathBuf> {
    if !shown.contains('…') {
        let name = PathBuf::from(shown);

        return Vec::from_iter(changed(&root.join(&name), since).then_some(name));
    }

    // a long name is cut on the screen: every file it can be
    let args = ["ls-files", "-z", "--cached", "--others", "--exclude-standard"];

    crate::infra::git::stdout(root, &args)
        .unwrap_or_default()
        .split_terminator('\0')
        .map(PathBuf::from)
        .filter(|name| same_file(shown, name) && changed(&root.join(name), since))
        .collect()
}

fn changed(file: &Path, since: SystemTime) -> bool {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| modified >= since)
}

/// What follows MARK in the bottom row of TERM.
fn answer<T>(term: &Term<T>, mark: &str) -> Option<String> {
    bottom_row(term)
        .strip_prefix(mark)
        .map(|answer| answer.replace('\0', ""))
}

/// 0 keys wait for their 2nd half and 0 macro records: both show at the right of the bottom row.
fn idle<T>(term: &Term<T>) -> bool {
    let row: Vec<char> = bottom_row(term).chars().collect();
    let (left, right) = row.split_at(row.len().saturating_sub(PENDING));
    let records = matches!(right, [.., '[', _, ']']);

    // the keys that can follow a half typed one are in a box: its edge can lie in this row
    let message = !matches!(row.first(), Some(' ' | '└'));

    let reaches = message && !matches!(left, [.., ' ' | '─', ' ' | '─']);

    right.iter().all(|cell| *cell == ' ') || row.iter().collect::<String>().starts_with(MARK) || reaches && !records
}

/// A prompt or a list's filter has the keys: the cursor is in the bottom row or in front of the list's `12/40`.
fn prompts<T>(term: &Term<T>) -> bool {
    let cursor = term.grid().cursor.point;

    if !term.mode().contains(TermMode::SHOW_CURSOR) {
        return false;
    }

    let row = cursor.line.0 as usize;
    let text: String = row_text(term, row).chars().skip(cursor.column.0).collect();
    let count = text.split('│').next().unwrap_or_default().split_whitespace().last();
    let counts = count.and_then(|count| count.split_once('/'));
    let number = |text: &str| !text.is_empty() && text.chars().all(|digit| digit.is_ascii_digit());
    let rule = |row: usize| row_text(term, row).chars().nth(cursor.column.0) == Some('─');

    if row + 1 == term.screen_lines() {
        return true;
    }

    row > 0
        && rule(row - 1)
        && rule(row + 1)
        && text.contains('│')
        && counts.is_some_and(|(some, all)| number(some) && number(all))
}

/// `n 12 src/a.rs ·`: the mode, the line, the file.
fn parse_here(answer: &str) -> Option<Here> {
    let mut words = answer.trim().splitn(3, ' ');
    let mode = words.next()?.chars().next()?;
    let line = words.next()?.parse().ok()?;
    let file = words
        .next()
        .and_then(|rest| rest.strip_suffix(END))
        .map(|name| name.trim().to_string());

    let shown = answer.trim().splitn(3, ' ').nth(2).unwrap_or_default().to_string();

    Some(Here {
        mode,
        line,
        file,
        shown,
    })
}

/// An open file in Helix's list.
#[derive(Clone, PartialEq)]
struct Row {
    /// Its number and flags: 2 cut names can look the same.
    id: String,
    file: String,
}

/// What Helix's list shows of the COUNT files it found.
#[derive(Clone, PartialEq)]
struct Page {
    count: usize,
    rows: Vec<Row>,
}

/// Helix's list of open files on TERM's screen while its prompt holds FILTER. None: it does not show that.
fn list<T>(term: &Term<T>, filter: &str) -> Option<Page> {
    let rows: Vec<Vec<char>> = (0..term.screen_lines())
        .map(|row| row_text(term, row).chars().collect())
        .collect();

    let header = rows.iter().position(|row| {
        let text: String = row.iter().collect();

        text.split_whitespace().take(4).collect::<Vec<_>>() == ["│", "id", "flags", "path"]
            || text.contains("│   id flags path")
    })?;

    let header_text = &rows[header];
    let path = header_text.windows(4).position(|word| word == ['p', 'a', 't', 'h'])?;
    let left = header_text[..path].iter().rposition(|cell| *cell == '│')?;
    let edge = path + header_text[path..].iter().position(|cell| *cell == '│')?;
    let prompt: String = rows[header.checked_sub(2)?][left + 1..edge].iter().collect();
    let (typed, count) = prompt.trim().rsplit_once(' ').unwrap_or(("", prompt.trim()));
    if typed.trim() != filter {
        return None;
    }

    let text = |cells: &[char]| cells.iter().filter(|cell| **cell != '\0').collect::<String>();

    let rows = rows[header + 1..]
        .iter()
        .take_while(|row| row[left] == '│')
        .map(|row| Row {
            id: text(&row[left + 1..path]).replace('>', "").trim().to_string(),
            file: text(&row[path..edge]).trim().to_string(),
        })
        .filter(|row| !row.file.is_empty())
        .collect();

    Some(Page {
        count: count.split_once('/')?.0.parse().ok()?,
        rows,
    })
}

/// SHOWN, a name off Helix's screen, can be FILE: cut names (`…`) and letters a cell cannot hold match too.
pub(super) fn same_file(shown: &str, file: &Path) -> bool {
    let plain = |text: &str| text.chars().filter(char::is_ascii).collect::<String>();
    let file = plain(&file.display().to_string());

    match shown.split_once('…') {
        Some((head, tail)) => file.starts_with(&plain(head)) && file.ends_with(&plain(tail)),
        None => plain(shown.trim_start_matches("./")) == file,
    }
}

#[cfg(test)]
#[path = "code_helix_tests.rs"]
mod tests;
