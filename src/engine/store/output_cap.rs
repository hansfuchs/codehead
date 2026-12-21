//! A tool result's output in the log: its first `HEAD` and last `TAIL` bytes (a verdict stands at
//! the end), with the cut's size in the mark between them. The whole output lies next to the log
//! (`outputs`). The model got all of it: `> tokens` counts the bytes of the mark too. The mark
//! names the lines of the whole output as well, so a closed row needs no read of the kept file.

/// Output of a tool result kept in the log.
pub(crate) const OUTPUT_CAP: usize = HEAD + TAIL;
const HEAD: usize = 1024;
const TAIL: usize = 3072;

const MARK: &str = "\n… +";
const UNIT: &str = " B";
const LINES_FROM: &str = " of ";
const LINES_UNIT: &str = " lines";

/// TEXT, over `OUTPUT_CAP` its start, `… +<cut bytes> B of <lines> lines` and its end.
pub(crate) fn cap_output(text: String) -> String {
    if text.len() <= OUTPUT_CAP {
        return text;
    }

    cut_middle(&text, HEAD, TAIL)
}

/// The first HEAD and last TAIL bytes of TEXT (at char boundaries), the size of the rest between.
pub(super) fn cut_middle(text: &str, head: usize, tail: usize) -> String {
    let head = text.floor_char_boundary(head);
    let tail = text.ceil_char_boundary(text.len() - tail);

    let lines = text.lines().count();

    format!(
        "{}{MARK}{}{UNIT}{LINES_FROM}{lines}{LINES_UNIT}\n{}",
        &text[..head],
        tail - head,
        &text[tail..]
    )
}

/// The kept start of OUTPUT, the bytes its mark names, its kept end. None: nothing is cut.
/// Older logs have the mark at the end, so 0 kept end.
pub(crate) fn cut_parts(output: &str) -> Option<(&str, usize, &str)> {
    mark(output).map(|(head, bytes, _, tail)| (head, bytes, tail))
}

/// The lines of the whole output the mark of OUTPUT names. None: nothing is cut, or an older mark.
pub(crate) fn cut_lines(output: &str) -> Option<usize> {
    mark(output).and_then(|(_, _, lines, _)| lines)
}

/// (kept start, cut bytes, lines of the whole output, kept end).
fn mark(output: &str) -> Option<(&str, usize, Option<usize>, &str)> {
    output.match_indices(MARK).find_map(|(at, _)| {
        let rest = &output[at + MARK.len()..];
        let (count, end) = rest.split_once(UNIT)?;

        let (lines, end) = match end.strip_prefix(LINES_FROM) {
            Some(said) => {
                let (lines, end) = said.split_once(LINES_UNIT)?;

                (Some(lines.parse().ok()?), end)
            }
            None => (None, end),
        };

        let end = end.strip_prefix('\n').or_else(|| end.is_empty().then_some(end))?;

        Some((&output[..at], count.parse().ok()?, lines, end))
    })
}

/// Bytes of the output the model got: the kept OUTPUT + the bytes its mark names (logs before
/// the mark had a size: the kept bytes only).
pub(crate) fn output_bytes(output: &str) -> usize {
    cut_parts(output).map_or(output.len(), |(head, cut, tail)| head.len() + cut + tail.len())
}

#[cfg(test)]
#[path = "output_cap_tests.rs"]
mod tests;
