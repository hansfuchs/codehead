//! JSON a tool got or gave, in rows an owner can read.

use serde_json::{Deserializer, Value};

/// shortcut: a longer text stays as it is, parse it off the draw thread when owners open such outputs.
const LONGEST: usize = 256 * 1024;

/// TEXT pretty-printed, when all of it is JSON objects or lists (1, or 1 per line).
pub(super) fn pretty(text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > LONGEST || !text.starts_with(['{', '[']) {
        return None;
    }

    let values: Vec<Value> = Deserializer::from_str(text)
        .into_iter()
        .collect::<Result<_, _>>()
        .ok()?;
    let shown: Vec<String> = values.iter().map(show).collect();

    Some(shown.join("\n"))
}

pub(super) fn show(value: &Value) -> String {
    let mut out = String::new();

    write(value, 0, &mut out);

    out
}

fn write(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            let items = fields
                .iter()
                .map(|(name, value)| (format!("{}: ", Value::from(name.as_str())), value));

            write_items(['{', '}'], items, depth, out);
        }
        Value::Array(items) if !items.is_empty() => {
            write_items(['[', ']'], items.iter().map(|item| (String::new(), item)), depth, out);
        }
        Value::String(text) => write_text(text, depth, out),
        _ => out.push_str(&value.to_string()),
    }
}

fn write_items<'value>(
    [open, close]: [char; 2],
    items: impl Iterator<Item = (String, &'value Value)>,
    depth: usize,
    out: &mut String,
) {
    out.push(open);

    for (i, (name, value)) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }

        new_line(depth + 1, out);
        out.push_str(&name);
        write(value, depth + 1, out);
    }

    new_line(depth, out);
    out.push(close);
}

/// A text of many lines keeps its lines, JSON in a text opens like the rest: `\n` and `\"` read badly.
fn write_text(text: &str, depth: usize, out: &mut String) {
    if text.starts_with(['{', '['])
        && let Ok(inner @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(text)
    {
        write(&inner, depth, out);
        return;
    }

    if !text.trim_end().contains('\n') {
        out.push_str(&Value::from(text.trim_end_matches('\n')).to_string());
        return;
    }

    out.push('"');

    for (i, line) in text.trim_end().lines().enumerate() {
        if i > 0 {
            new_line(depth + 1, out);
        }

        out.push_str(line);
    }

    out.push('"');
}

fn new_line(depth: usize, out: &mut String) {
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
}

#[cfg(test)]
#[path = "chat_sections_json_tests.rs"]
mod tests;
