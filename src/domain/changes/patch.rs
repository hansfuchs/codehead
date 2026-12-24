//! A part of a file's diff as a patch of its own: the picked lines alone, for `git apply` (stage, stash).

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The picked lines of 1 file. A removed line: the new-side number it sits before, its text. ALL: every change.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pick {
    pub adds: BTreeSet<u32>,
    pub dels: BTreeSet<(u32, String)>,
    pub all: bool,
}

impl Pick {
    pub(crate) fn is_empty(&self) -> bool {
        !self.all && self.adds.is_empty() && self.dels.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dir {
    Forward,
    Reverse,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Ctx,
    Old,
    New,
    /// `\ No newline at end of file`.
    Mark,
}

/// `-a,b` / `+c,d` of a hunk head: (start, count).
fn range(field: &str) -> Option<(u32, u32)> {
    let mut it = field.get(1..)?.split(',');
    let start = it.next()?.parse().ok()?;
    let count = it.next().map_or(Some(1), |text| text.parse().ok())?;

    Some((start, count))
}

/// The patch of the changes of DIFF (1 file, unified, any -U) that P picks, for DIR. None: 0 picked change.
pub(super) fn pick(diff: &str, pick: &Pick, direction: Dir) -> Option<String> {
    let mut selection = PatchSelection {
        pick,
        direction,
        header: PatchHeader::default(),
        hunks: Vec::new(),
        new_line: 0,
        kept: false,
    };

    // `lines()` would drop the `\r` of a CRLF file
    for line in diff.split_terminator('\n') {
        selection.line(line)?;
    }

    selection.finish()
}

#[derive(Default)]
struct PatchHeader {
    old_path: String,
    new_path: String,
    old_null: bool,
    new_null: bool,
    mode: String,
}

struct HunkRange {
    old_start: u32,
    old_count: u32,
    new_start: u32,
    new_count: u32,
}

struct PatchHunk {
    range: HunkRange,
    lines: Vec<(Role, String)>,
}

struct PatchSelection<'pick> {
    pick: &'pick Pick,
    direction: Dir,
    header: PatchHeader,
    hunks: Vec<PatchHunk>,
    new_line: u32,
    kept: bool,
}

#[derive(Default)]
struct PatchBody {
    text: String,
    delta: i64,
    old_lines: u32,
    new_lines: u32,
}

impl PatchSelection<'_> {
    fn line(&mut self, line: &str) -> Option<()> {
        if self.hunks.is_empty() || line.starts_with("@@ ") {
            header_line(line, self)?;
            return Some(());
        }

        if line.starts_with('\\') {
            marker(line, self);
            return Some(());
        }

        let (prefix, text) = line
            .as_bytes()
            .first()
            .map_or((b' ', ""), |&prefix| (prefix, &line[1..]));

        if !matches!(prefix, b' ' | b'+' | b'-') {
            return Some(());
        }

        let role = role(prefix, text, self);

        self.kept = role.is_some();

        if let (Some(role), Some(hunk)) = (role, self.hunks.last_mut()) {
            hunk.lines.push((role, text.to_string()));
        }

        Some(())
    }

    fn finish(mut self) -> Option<String> {
        let mut body = PatchBody::default();

        for hunk in &mut self.hunks {
            end_last_line(&mut hunk.lines);
            body.hunk(hunk, self.direction);
        }

        if body.text.is_empty() {
            return None;
        }

        Some(self.header.render(&body) + &body.text)
    }
}

/// A kept last line without a newline, with a line after it now: it gets its newline, else git joins the 2.
fn end_last_line(lines: &mut Vec<(Role, String)>) {
    let Some(mark) = lines.iter().position(|(role, _)| *role == Role::Mark) else {
        return;
    };
    if mark == 0 || mark + 1 == lines.len() || lines[mark - 1].0 != Role::Ctx {
        return;
    }

    let text = lines[mark - 1].1.clone();

    lines[mark - 1].0 = Role::Old;
    lines.insert(mark + 1, (Role::New, text));
}

fn selected_role(selected: bool, direction: Dir, role: Role) -> Option<Role> {
    if selected {
        return Some(role);
    }

    match (role, direction) {
        (Role::Old, Dir::Forward) | (Role::New, Dir::Reverse) => Some(Role::Ctx),
        _ => None,
    }
}

impl PatchHeader {
    fn line(&mut self, line: &str) {
        let paths = line.strip_prefix("diff --git ").and_then(|rest| rest.split_once(" b/"));

        if let Some((old, new)) = paths {
            self.old_path = old.trim_start_matches("a/").to_string();
            new.clone_into(&mut self.new_path);
        } else if let Some(mode) = line
            .strip_prefix("new file mode ")
            .or_else(|| line.strip_prefix("deleted file mode "))
        {
            mode.trim().clone_into(&mut self.mode);
        } else if let Some(path) = line.strip_prefix("--- ") {
            set_old_path(path, self);
        } else if let Some(path) = line.strip_prefix("+++ ") {
            set_new_path(path, self);
        }
    }

    fn render(&mut self, body: &PatchBody) -> String {
        if self.old_path.is_empty() {
            self.old_path.clone_from(&self.new_path);
        }

        if self.new_path.is_empty() {
            self.new_path.clone_from(&self.old_path);
        }

        let mode = if self.mode.is_empty() { "100644" } else { &self.mode };
        let (old, new) = (quoted('a', &self.old_path), quoted('b', &self.new_path));
        let mut header = format!("diff --git {old} {new}\n");

        if self.old_null && body.old_lines == 0 {
            let _ = write!(header, "new file mode {mode}\n--- /dev/null\n");
        } else {
            let _ = writeln!(header, "--- {old}");
        }

        if self.new_null && body.new_lines == 0 {
            header = header.replacen(
                &format!("--- {old}\n"),
                &format!("deleted file mode {mode}\n--- {old}\n"),
                1,
            );
            header.push_str("+++ /dev/null\n");
        } else {
            let _ = writeln!(header, "+++ {new}");
        }

        header
    }
}

impl PatchHunk {
    fn changed(&self) -> bool {
        self.lines.iter().any(|(role, _)| matches!(role, Role::Old | Role::New))
    }

    fn counts(&self) -> (u32, u32) {
        let old = self
            .lines
            .iter()
            .filter(|(role, _)| matches!(role, Role::Ctx | Role::Old))
            .count() as u32;
        let new = self
            .lines
            .iter()
            .filter(|(role, _)| matches!(role, Role::Ctx | Role::New))
            .count() as u32;

        (old, new)
    }
}

impl HunkRange {
    fn starts(&self, direction: Dir, delta: i64) -> (i64, i64) {
        match direction {
            Dir::Forward => {
                let first = first_line(self.old_start, self.old_count);

                (first, first + delta)
            }
            Dir::Reverse => {
                let first = first_line(self.new_start, self.new_count);

                (first - delta, first)
            }
        }
    }
}

fn first_line(start: u32, count: u32) -> i64 {
    i64::from(if count == 0 { start + 1 } else { start })
}

fn patch_start(first: i64, count: u32) -> i64 {
    (if count == 0 { first - 1 } else { first }).max(0)
}

impl PatchBody {
    fn hunk(&mut self, hunk: &PatchHunk, direction: Dir) {
        if !hunk.changed() {
            return;
        }

        let (old, new) = hunk.counts();
        let (old_first, new_first) = hunk.range.starts(direction, self.delta);
        let _ = writeln!(
            self.text,
            "@@ -{},{old} +{},{new} @@",
            patch_start(old_first, old),
            patch_start(new_first, new)
        );

        for (role, text) in &hunk.lines {
            append_line(&mut self.text, *role, text);
        }

        self.delta += i64::from(new) - i64::from(old);
        self.old_lines += old;
        self.new_lines += new;
    }
}

fn append_line(output: &mut String, role: Role, text: &str) {
    match role {
        Role::Ctx => output.push(' '),
        Role::Old => output.push('-'),
        Role::New => output.push('+'),
        Role::Mark => {}
    }

    output.push_str(text);
    output.push('\n');
}

#[cfg(test)]
#[path = "patch_tests.rs"]
mod tests;

fn header_line(line: &str, selection: &mut PatchSelection<'_>) -> Option<()> {
    let Some(header) = line.strip_prefix("@@ ") else {
        selection.header.line(line);
        return Some(());
    };

    let mut ranges = header.split(' ');
    let (old_start, old_count) = ranges.next().and_then(range)?;
    let (new_start, new_count) = ranges.next().and_then(range)?;

    selection.new_line = new_start;
    selection.hunks.push(PatchHunk {
        range: HunkRange {
            old_start,
            old_count,
            new_start,
            new_count,
        },
        lines: Vec::new(),
    });

    Some(())
}

fn marker(line: &str, selection: &mut PatchSelection<'_>) {
    if !selection.kept {
        return;
    }

    if let Some(hunk) = selection.hunks.last_mut() {
        hunk.lines.push((Role::Mark, line.to_string()));
    }
}

/// TEXT as the diff view holds it: tabs as spaces, 0 `\r` of a CRLF file.
fn shown(text: &str) -> String {
    text.strip_suffix('\r').unwrap_or(text).replace('\t', "    ")
}

fn role(prefix: u8, text: &str, selection: &mut PatchSelection<'_>) -> Option<Role> {
    match prefix {
        b' ' => {
            selection.new_line += 1;
            Some(Role::Ctx)
        }
        b'+' => {
            let selected = selection.pick.all || selection.pick.adds.contains(&selection.new_line);

            selection.new_line += 1;
            selected_role(selected, selection.direction, Role::New)
        }
        b'-' => {
            let selected = selection.pick.all || selection.pick.dels.contains(&(selection.new_line, shown(text)));

            selected_role(selected, selection.direction, Role::Old)
        }
        _ => None,
    }
}

fn set_old_path(path: &str, header: &mut PatchHeader) {
    let path = crate::infra::git::header_path(path);

    header.old_null = path.is_none();
    header.old_path = path.unwrap_or_default();
}

fn set_new_path(path: &str, header: &mut PatchHeader) {
    let path = crate::infra::git::header_path(path);

    header.new_null = path.is_none();
    header.new_path = path.unwrap_or_default();
}

/// NAME for a patch header: C-quoted when a character in it would end or change it.
fn quoted(side: char, name: &str) -> String {
    let odd = |character: char| character.is_ascii_control() || matches!(character, '"' | '\\');
    if !name.contains(odd) {
        return format!("{side}/{name}");
    }

    let mut text = format!("\"{side}/");

    for character in name.chars() {
        if odd(character) {
            let _ = write!(text, "\\{:03o}", u32::from(character));
        } else {
            text.push(character);
        }
    }

    text + "\""
}
