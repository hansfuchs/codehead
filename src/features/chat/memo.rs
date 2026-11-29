use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use ratatui::text::Span;

use crate::ui::markdown::Row;

type Map = HashMap<u64, Rc<Vec<Row>>>;

thread_local! {
    /// (used since the last full draw, used in the full draw before).
    static MEMO: RefCell<(Map, Map)> = RefCell::default();
    /// Keys used in this frame.
    static FRAME: RefCell<HashSet<u64>> = RefCell::default();
}

fn get(key: u64, make: impl FnOnce() -> Vec<Row>) -> Vec<Row> {
    FRAME.with_borrow_mut(|frame| frame.insert(key));

    let hit = MEMO.with_borrow_mut(|(cur, prev)| {
        if let Some(rows) = cur.get(&key) {
            return Some(rows.clone());
        }

        let rows = prev.remove(&key)?;

        cur.insert(key, rows.clone());
        Some(rows)
    });

    let rows = hit.unwrap_or_else(|| {
        let rows = Rc::new(make());

        MEMO.with_borrow_mut(|(cur, _)| cur.insert(key, rows.clone()));
        rows
    });

    rows.as_ref().clone()
}

fn key(what: &str, width: usize, prefix: &[Span<'static>], input: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut hasher = DefaultHasher::new();

    (
        what,
        width,
        prefix,
        crate::ui::theme::pal(),
        crate::ui::markdown::marks_hash(),
    )
        .hash(&mut hasher);
    input(&mut hasher);
    hasher.finish()
}

pub(crate) fn markdown(text: &str, width: usize, prefix: &[Span<'static>]) -> Vec<Row> {
    get(key("md", width, prefix, |hasher| text.hash(hasher)), || {
        crate::ui::markdown::markdown(text, width, prefix)
    })
}

pub(crate) fn call(call: &super::Call, width: usize, margin: &[Span<'static>]) -> Vec<Row> {
    // the input hashed in place: 0 JSON text built per call and frame
    let memo_key = key("call", width, margin, |hasher| {
        (&call.id, &call.name, &call.output).hash(hasher);
        hash_json(&call.input, hasher);
    });

    get(memo_key, || super::call_rows(call, width, margin))
}

/// VALUE into HASHER, its structure and every scalar (keys in order).
fn hash_json(value: &serde_json::Value, hasher: &mut DefaultHasher) {
    use serde_json::Value;

    std::mem::discriminant(value).hash(hasher);

    // the length too: `[[], []]` and `[[[]]]` differ
    match value {
        Value::Array(items) => items.len(),
        Value::Object(fields) => fields.len(),
        _ => 0,
    }
    .hash(hasher);

    match value {
        Value::Null => {}
        Value::Bool(flag) => flag.hash(hasher),
        Value::Number(number) => number.hash(hasher),
        Value::String(text) => text.hash(hasher),
        Value::Array(items) => items.iter().for_each(|item| hash_json(item, hasher)),
        Value::Object(fields) => fields.iter().for_each(|(name, item)| {
            name.hash(hasher);
            hash_json(item, hasher);
        }),
    }
}

/// Fewer missing bodies than this: 0 worker threads (their start costs more than they save).
const WARM_MIN: usize = 64;

/// A markdown body a draw is about to lay out: text, width, prefix.
pub(crate) type Job<'text> = (&'text str, usize, Vec<Span<'static>>);

/// The bodies of JOBS not in the memo yet, laid out on worker threads ahead of a full draw: a
/// long thread opened, resized or refolded waits for the slowest worker, not for the sum.
pub(crate) fn warm_markdown(jobs: Vec<Job<'_>>) {
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(8);
    let mut seen = HashSet::new();
    let missing: Vec<(u64, Job<'_>)> = jobs
        .into_iter()
        .map(|job| (key("md", job.1, &job.2, |hasher| job.0.hash(hasher)), job))
        .filter(|(key, _)| seen.insert(*key))
        .filter(|(key, _)| MEMO.with_borrow(|(cur, prev)| !cur.contains_key(key) && !prev.contains_key(key)))
        .collect();

    if missing.len() < WARM_MIN || workers < 2 {
        return;
    }

    let marks = crate::ui::markdown::marks();

    let made: Vec<(u64, Vec<Row>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = missing
            .chunks(missing.len().div_ceil(workers))
            .map(|part| {
                let marks = marks.clone();

                scope.spawn(move || lay_out(part, marks))
            })
            .collect();

        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .flatten()
            .collect()
    });

    MEMO.with_borrow_mut(|(cur, _)| cur.extend(made.into_iter().map(|(key, rows)| (key, Rc::new(rows)))));
}

/// The rows of PART on this worker thread, its mentions colored by MARKS (the draw's roster).
fn lay_out(part: &[(u64, Job<'_>)], marks: Vec<(String, ratatui::style::Color)>) -> Vec<(u64, Vec<Row>)> {
    crate::ui::markdown::set_marks(marks);
    part.iter()
        .map(|(key, (text, width, prefix))| (*key, crate::ui::markdown::markdown(text, *width, prefix)))
        .collect()
}

/// The bodies the memo holds (current and last full draw).
#[cfg(test)]
pub(crate) fn entries() -> usize {
    MEMO.with_borrow(|(cur, prev)| cur.len() + prev.len())
}

/// End of a full draw: bodies this draw did not use go.
pub(crate) fn sweep() {
    MEMO.with_borrow_mut(|(cur, prev)| *prev = std::mem::take(cur));
    FRAME.with_borrow_mut(HashSet::clear);
}

/// End of a frame on kept rows: the current turn's bodies it did not use go (a streamed
/// text's earlier states); the kept rows' bodies stay for the next full draw.
pub(crate) fn sweep_frame() {
    let used = FRAME.take();

    MEMO.with_borrow_mut(|(cur, _)| cur.retain(|key, _| used.contains(key)));
}
