//! The files of a `git diff -U0` output: lines added and removed, new-side line ranges.

use super::MAX_RANGES;

/// A file in a change: path, lines added, removed, new-side line ranges, new / deleted.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct File {
    pub(super) path: String,
    pub(super) add: usize,
    pub(super) del: usize,
    pub(super) ranges: Vec<(usize, usize)>,
    pub(super) new: bool,
    pub(super) gone: bool,
}

impl File {
    pub(super) fn label(&self) -> String {
        let mut text = self.path.clone();

        if !self.new && !self.gone && !self.ranges.is_empty() {
            let mut ranges: Vec<String> = self.ranges.iter().take(MAX_RANGES).map(range_label).collect();

            append_range_remainder(&mut ranges, self);

            text.push(':');
            text.push_str(&ranges.join(", "));
        }

        let tag = if self.new {
            " (new)".to_string()
        } else if self.gone {
            " (deleted)".to_string()
        } else {
            format!(" (+{} −{})", self.add, self.del)
        };

        text + &tag
    }
}

/// Files of `git diff -U0 -w` output DIFF (whitespace-only changes left out).
pub(super) fn files(diff: &str) -> Vec<File> {
    let mut out: Vec<File> = Vec::new();
    let mut old: Option<String> = None;

    // a removed `-- x` reads `--- x`: headers stand before a file's 1st hunk only
    let mut header = true;

    for line in diff.lines() {
        header = line.starts_with("diff --git ") || (header && !line.starts_with("@@ "));

        if let Some(path) = line.strip_prefix("--- ").filter(|_| header) {
            old = crate::infra::git::header_path(path);
        } else if let Some(path) = line.strip_prefix("+++ ").filter(|_| header) {
            let file = diff_file(path, old.as_deref());

            out.push(file);
        } else if let Some(hunk) = line.strip_prefix("@@ ")
            && let Some(file) = out.last_mut()
        {
            append_range(file, hunk);
        } else if line.starts_with('+') {
            count_added_line(&mut out);
        } else if line.starts_with('-')
            && let Some(file) = out.last_mut()
        {
            file.del += 1;
        }
    }

    out
}

fn count_added_line(out: &mut [File]) {
    if let Some(file) = out.last_mut() {
        file.add += 1;
    }
}

fn append_range_remainder(labels: &mut Vec<String>, file: &File) {
    if file.ranges.len() > MAX_RANGES {
        labels.push("…".into());
    }
}

fn range_label(&(start, end): &(usize, usize)) -> String {
    if start == end {
        start.to_string()
    } else {
        format!("{start}-{end}")
    }
}

// `@@ -a,b +c,d @@`: new side c..c+d-1 (d 0: lines removed after c)
fn append_range(file: &mut File, hunk: &str) {
    let Some(new) = hunk.split(' ').find(|side| side.starts_with('+')) else {
        return;
    };

    let mut numbers = new[1..].split(',');
    let first: usize = numbers.next().and_then(|number| number.parse().ok()).unwrap_or(0);
    let len: usize = numbers.next().and_then(|number| number.parse().ok()).unwrap_or(1);

    let (start, end) = if len == 0 {
        (first.max(1), first.max(1))
    } else {
        (first, first + len - 1)
    };

    match file.ranges.last_mut() {
        Some(last) if start <= last.1 + 1 => last.1 = last.1.max(end),
        _ => file.ranges.push((start, end)),
    }
}

fn diff_file(path: &str, old: Option<&str>) -> File {
    match crate::infra::git::header_path(path) {
        None => File {
            path: old.unwrap_or_default().to_string(),
            gone: true,
            ..File::default()
        },
        Some(path) => File {
            path,
            new: old.is_none(),
            ..File::default()
        },
    }
}
