//! A tool result's output in the log: cut to `OUTPUT_CAP`, with the cut's size in its mark. The
//! model got the whole output: `> tokens` counts the bytes of the mark too.

/// Output of a tool result kept in the log.
pub(crate) const OUTPUT_CAP: usize = 4096;

const MARK: &str = "\n… +";
const UNIT: &str = " B";

/// TEXT cut to `OUTPUT_CAP` at a char boundary, then `… +<cut bytes> B`.
pub(crate) fn cap_output(mut text: String) -> String {
    if text.len() <= OUTPUT_CAP {
        return text;
    }

    let mut end = OUTPUT_CAP;

    while !text.is_char_boundary(end) {
        end -= 1;
    }

    let cut = text.len() - end;

    text.truncate(end);

    text + &format!("{MARK}{cut}{UNIT}")
}

/// Bytes of the output the model got: the kept OUTPUT + the bytes its mark names (logs before
/// the mark had a size: the kept bytes only).
pub(crate) fn output_bytes(output: &str) -> usize {
    let cut = output
        .rsplit_once(MARK)
        .and_then(|(kept, tail)| Some((kept, tail.strip_suffix(UNIT)?.parse::<usize>().ok()?)));

    match cut {
        Some((kept, cut)) => kept.len() + cut,
        None => output.len(),
    }
}

#[cfg(test)]
#[path = "output_cap_tests.rs"]
mod tests;
